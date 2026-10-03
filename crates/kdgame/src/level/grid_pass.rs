//! GPU-часть тактической гекс-накладки: четыре смешиваемых текстурных слоя прямо на геометрии
//! уровня — маршрут (`path_grid`), край зоны досягаемости хода (`front_grid`), точки перехода
//! (`joint_grid`) и слой посадки (`land_grid`, портом не заполняется).
//!
//! # `PathShowDrv` ничего не рисует
//!
//! `PathShowDrv` — драйвер ввода/режима: кладёт `vector<pair<int,int>>` координат в глобальный
//! синглтон (`sub_5478C0` задаёт список клеток слоя, `sub_547BB0` включает/выключает слой). Растеризует
//! ОТДЕЛЬНЫЙ объект (ctor `sub_585BB0`, 0x1FFC байт): четыре слоя по 2028 байт, у каждого своё имя
//! шейдера и масштаб UV (всегда `1.0`, [`UV_SCALE`]). Модуль — GPU-реконструкция этого объекта.
//! `sub_585BB0` — только КОНСТРУКТОР; покадровый вход — `sub_585D60` ([`DRAW_ORDER`]).
//!
//! # Геометрия (`sub_585DE0`, `sub_586160`), дизассемблер
//!
//! Гекс — шесть вершин:
//!
//! ```text
//! c_k = centre + (R * -sin(theta_k), R * cos(theta_k), ZLIFT),  theta_k = k * pi/3,  k = 0..6
//! ```
//!
//! [`HEX_CORNER_RADIUS`] `R = 1/sqrt(3)` — литерал `.data 0x7079C8`, байты `3a cd 13 3f` = `0x3F13CD3A` =
//! `0.577_350_26` с точностью до ULP, не `0.577_350_3` (`0x3F13CD3B`, на ULP больше):
//! [`corner_zero_matches_the_disassembled_bits_exactly`] держит верный. `crate::logic::hex` (`sub_40E9F0`,
//! `crate::logic::hex::R`) несёт ту же константу — модули совпадают до бита. [`ZLIFT`] = `0.1`, литерал
//! `0x682D40` (`0x3DCCCCCD`) — подобранный подъём вместо depth bias. Гекс POINTY-TOP: при `theta=0` угол в
//! `centre + (0, R, ZLIFT)` (прямо `+Y`, как «шаг ряда +Y» odd-r в `crate::logic::hex`): ширина по `X` `1.0`,
//! высота по `Y` `2*R = 1.154701` ([`crate::logic::hex::HEX_STEP_Y`] вдвое).
//!
//! Двенадцать индексов на гекс (`sub_585DE0`, `D3DPT_TRIANGLELIST`, четыре треугольника веером от угла 1):
//! `(1,5,0) (1,4,5) (1,3,4) (1,2,3)` ([`FAN`]).
//! [`the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap`] проверяет по ПЛОЩАДИ
//! (шнуровка), что веер — настоящее разбиение. Порядок обхода recon не задаёт (в `.shader` всех четырёх
//! материалов нет `cull`), поэтому отсечение граней выключено ([`GridLayer::create`]).
//!
//! # Склейка вершин соседних гексов
//!
//! `sub_5860B0` склеивает вершины хеш-таблицей, точность ключа не восстановлена. Замер порта: при `theta_k` на
//! гекс общие углы расходятся на несколько ULP (угол 5 гекса `(0,0,0)` и угол 1 соседа `(1,0,0)` — одна точка,
//! `0.5000000596` против `0.4999999404`, зазор `1.192e-7`). Ключ из точных бит эту пару не склеит, но склеивает
//! остальные (на `h_house` 26334 угла → 18930, −28 %). Остаток закрывает [`quantize`]: округление до
//! [`QUANTIZE_UNITS_PER_WORLD_UNIT`] перед хешем. Порог лежит строго между двумя замерами по корпусу: шум
//! ULP `1.192e-7` и наименьший настоящий зазор склона по 837 640 парам соседей 31 сетки — `2.399832e-5`
//! (`suburbia.grid`, гексы `(60,41)` и `(60,42)`). При `1e6` (корзина `1e-6`) запас ~8x над шумом и ~24x под
//! минимумом; [`a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`] — регрессия на ИЗМЕРЕННЫЙ зазор:
//! прежние `1e-5` и ослабление до `1e-3` проходили тесты и схлопывали `h_house` с 14967 до 11150 вершин
//! (−25 %), заварив настоящие ступени. Все шесть углов гекса получают z центра, поэтому «склейка только на
//! ровном, разлёт на ступени» держится, пока ступень больше нескольких микроединиц.
//!
//! UV (`sub_586160`, обе константы по дизассемблеру): `uv = (x * s, y * s * 1.1547005 * 0.5)`, `x, y` — СВОЯ
//! мировая позиция вершины (планарная проекция, не центр гекса — иначе узор `path_grid.tga` не ляжет на гекс),
//! `s` — масштаб слоя ([`GridLayerSetup::uv_scale`], `1.0`, [`UV_SCALE`]). При `s=1` `uv.y = y / sqrt(3)`:
//! текстура тайлится по ВСЕМУ уровню (тайл `readyeffects/special/*.tga` — один столбец и два ряда сетки: повтор
//! каждые `1.0` по `u` и `sqrt(3)` по `v`, контур гекса на границе тайла). Сэмплер — `Repeat`, не `ClampToEdge`.
//! Четыре `.tga` — обычный Targa с заголовком: 262 188 байт = 18-байтовый заголовок типа 2 + `256*256*4` + 26-байтовый
//! футер, 32 bpp, дескриптор `0x08` (начало слева внизу, как и bottom-up конвенция рендера).
//!
//! # Порядок отрисовки (`sub_585D60`)
//!
//! Покадрово `joint -> path -> land -> front`, front только если включён его флаг И `sub_5C3800() == 0` — то есть
//! В БОЮ (`sub_5C3800` = `cmp byte [ecx+0x10], al; sete al`, «НЕ в бою»; четвёртый draw в `sub_585D60` стоит за
//! `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, [ПСК 0x585D60]). Порядок фиксирует [`DRAW_ORDER`];
//! условие боя — не дело модуля (вопрос содержимого): `crate::level::scene::GameScene::grid_overlay_layers`
//! не отдаёт [`GridOverlayLayers::front`] вне боя, как флаг слоя оригинала (`sub_547BB0`). Маркера «гекс
//! недостижим» нет ни в данных, ни в дизассемблере: недостижимый гекс просто не попадает в список слоя —
//! красную подсветку не выдумывать.
//!
//! Цвет только из текстуры: ни у одного из четырёх материалов нет `rgbGen`/`alphaGen vertex`
//! (`Shaders.sys/effects.shader:1607-1640`), а диффуз-слот (`+24` 44-байтовой вершины) оригинал оставляет
//! мусором стека — поэтому [`HexVertex`] цвета не несёт.
//!
//! [`corner_zero_matches_the_disassembled_bits_exactly`]: tests::corner_zero_matches_the_disassembled_bits_exactly
//! [`the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap`]: tests::the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap
//! [`a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`]: tests::a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};

use super::assets::DecodedTexture;

/// Литерал `sub_585DE0` (`.data @ 0x7079C8`, байты `3a cd 13 3f`): `1/sqrt(3)`, радиус угла гекса (`R` в выкладках).
/// Назван не `R`, чтобы не путать с приватным `logic::hex::R` (совпадают до бита, см. модуль).
pub const HEX_CORNER_RADIUS: f32 = 0.577_350_26;

/// Литерал `sub_585DE0` (`.data @ 0x682D40`, байты `cd cc cc 3d`): подобранный подъём над полом вместо depth bias.
pub const ZLIFT: f32 = 0.1;

/// Литерал `sub_586160` (байты `3a cd 93 3f`): `2/sqrt(3)`, ниже делится пополам в множитель `uv.y`.
const UV_Y_CONST: f32 = 1.154_700_5;

/// Масштаб UV всех шипнутых слоёв (`sub_585BB0` ставит `1.0`; `tcmod scale` в четырёх стенцилах `effects.shader` нет).
/// Проходит как [`GridLayerSetup::uv_scale`]: у оригинала это поле структуры слоя.
pub const UV_SCALE: f32 = 1.0;

/// Размер корзины [`quantize`] (корзин на мировую единицу); порог между шумом ULP `1.192e-7` и минимальным зазором корпуса `2.399832e-5` (см. модуль).
const QUANTIZE_UNITS_PER_WORLD_UNIT: f64 = 1_000_000.0;

/// Веер `sub_585DE0` как ЛОКАЛЬНЫЕ индексы углов [`hex_corners`]: `(1,5,0) (1,4,5) (1,3,4) (1,2,3)`, общий угол `1`.
const FAN: [[usize; 3]; 4] = [[1, 5, 0], [1, 4, 5], [1, 3, 4], [1, 2, 3]];

/// Вершина гекс-накладки: позиция мировая; `normal` — константа `(0, 0, 1)`, которую пишет оригинал (света нет, слот
/// в 44-байтовой вершине есть).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HexVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// Шесть углов гекса с центром `centre` в порядке `sub_585DE0` (`c_k`, `theta_k = k * pi/3`).
#[must_use]
pub fn hex_corners(centre: [f32; 3]) -> [[f32; 3]; 6] {
    let mut corners = [[0.0f32; 3]; 6];
    for (k, corner) in corners.iter_mut().enumerate() {
        let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
        let (sin_t, cos_t) = theta.sin_cos();
        *corner = [
            centre[0] - HEX_CORNER_RADIUS * sin_t,
            centre[1] + HEX_CORNER_RADIUS * cos_t,
            centre[2] + ZLIFT,
        ];
    }
    corners
}

/// UV `sub_586160` для поднятого угла: планарная проекция СВОИХ `(x, y)` угла, не центра гекса.
#[must_use]
pub fn hex_uv(corner: [f32; 3], uv_scale: f32) -> [f32; 2] {
    [
        corner[0] * uv_scale,
        corner[1] * uv_scale * UV_Y_CONST * 0.5,
    ]
}

/// Квантует компонент позиции до [`QUANTIZE_UNITS_PER_WORLD_UNIT`] для ключа склейки [`build_hex_layer_into`] (см. модуль).
#[must_use]
fn quantize(value: f32) -> i64 {
    (f64::from(value) * QUANTIZE_UNITS_PER_WORLD_UNIT).round() as i64
}

/// Строит дедуплицированные буферы вершин/индексов слоя по центрам гексов В переданные буферы (чистит их) —
/// переиспользующая половина [`build_hex_layer`]. [`GridLayer::update`] зовёт её каждый кадр со своими
/// постоянными `Vec`/`HashMap`, поэтому неизменная накладка ничего не аллоцирует.
///
/// Индексы `u32`: самая большая сетка (`cybercenter.grid`, `83*98 = 8134` гексов) влезла бы и в `u16`, но `u32`
/// не привязывает корректность к максимуму корпуса (моды).
fn build_hex_layer_into(
    centres: &[[f32; 3]],
    uv_scale: f32,
    vertices: &mut Vec<HexVertex>,
    indices: &mut Vec<u32>,
    seen: &mut HashMap<[i64; 3], u32>,
) {
    vertices.clear();
    indices.clear();
    seen.clear();
    for &centre in centres {
        let corners = hex_corners(centre);
        let mut local = [0u32; 6];
        for (k, corner) in corners.iter().enumerate() {
            let key = [
                quantize(corner[0]),
                quantize(corner[1]),
                quantize(corner[2]),
            ];
            let index = *seen.entry(key).or_insert_with(|| {
                let vertex = HexVertex {
                    position: *corner,
                    normal: [0.0, 0.0, 1.0],
                    uv: hex_uv(*corner, uv_scale),
                };
                let next = vertices.len() as u32;
                vertices.push(vertex);
                next
            });
            local[k] = index;
        }
        for triangle in FAN {
            for corner in triangle {
                indices.push(local[corner]);
            }
        }
    }
}

/// Строит дедуплицированные буферы слоя по центрам гексов, как `sub_585DE0`/`sub_5860B0` строят один из четырёх
/// 2028-байтовых слоёв оригинала. Чистая CPU-геометрия без wgpu — шов для тестов; аллоцирует заново, а
/// [`GridLayer::update`] зовёт [`build_hex_layer_into`].
///
/// Центры, чьи углы ближе допуска [`quantize`], делят угол; у различных клеток шаг гекса `1.0`, поэтому склейка
/// срабатывает только между СОСЕДНИМИ гексами.
#[must_use]
pub fn build_hex_layer(centres: &[[f32; 3]], uv_scale: f32) -> (Vec<HexVertex>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(centres.len() * 2);
    let mut indices = Vec::with_capacity(centres.len() * 12);
    let mut seen = HashMap::with_capacity(centres.len() * 2);
    build_hex_layer_into(centres, uv_scale, &mut vertices, &mut indices, &mut seen);
    (vertices, indices)
}

/// Центры гексов четырёх слоёв на кадр — мировые, уже разрешённые вызывающим
/// (`crate::level::scene::GameScene::grid_overlay_layers`), так что модуль не знает, что такое индекс гекса.
/// Порядок полей — номера слотов оригинала (`game.mark_path`=0, `game.mark_wave_front`=1, `game.mark_exit_zone`=2,
/// `game.mark_lands`=3); порядок ОТРИСОВКИ — [`DRAW_ORDER`], соответствие записано в [`Self::slots`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridOverlayLayers {
    pub path: Vec<[f32; 3]>,
    /// Слот 1, `front_grid`: край зоны досягаемости хода (`PassField::border`, не вся зона): цепочка `sub_5C1E80` ->
    /// `sub_55C270` -> `sub_55D3B0` -> `sub_55A080` ([`crate::logic::path::PassField::border`]) отдаёт менеджеру накладки именно `border`.
    pub front: Vec<[f32; 3]>,
    pub joint: Vec<[f32; 3]>,
    /// Слот 3, `land_grid`: у порта всегда пуст (транспорт и зоны высадки вне объёма).
    pub land: Vec<[f32; 3]>,
}

impl GridOverlayLayers {
    /// Четыре гекс-слоя в порядке СЛОТОВ (индекс `i` — слот `i`), не отрисовки — единственное место, где соответствие
    /// `SLOT_*` <-> поле записано кодом ([`GridPass::update`] и [`super::gpu::GridMaterials::slots`]).
    /// Пятый слот ([`SLOT_CONTOUR`], `purewhite`) сюда не входит: его содержимое ([`ContourStroke`]) — отдельный вход
    /// ([`GridPass::update_contours`]) с собственной проверкой равенства.
    fn slots(&self) -> [&Vec<[f32; 3]>; 5] {
        // Пятый слот — заглушка под CONTOUR_LAYER (в `update` исключён из цикла: геометрия контуров идёт своим входом).
        let mut slots = [&self.path, &self.path, &self.path, &self.path, &self.path];
        slots[SLOT_PATH] = &self.path;
        slots[SLOT_FRONT] = &self.front;
        slots[SLOT_JOINT] = &self.joint;
        slots[SLOT_LAND] = &self.land;
        slots
    }
}

/// Материал одного слоя в объёме, нужном [`GridPass`] (аналог [`super::gpu::HaloMaterial`] для спрайтового прохода).
pub struct GridLayerSetup<'a> {
    pub name: &'a str,
    pub texture: &'a DecodedTexture,
    /// Из `blendfunc` материала (`blendfunc blend` у всех четырёх шипнутых) через общий `blend_state` рендера.
    pub blend: Option<wgpu::BlendState>,
    /// Масштаб UV слоя — [`UV_SCALE`] (`1.0`) у всех шипнутых, но у оригинала поле слоя, поэтому не зашит в [`GridLayer::update`].
    pub uv_scale: f32,
}

/// GPU-настройки [`GridPass`]: опциональная настройка на слот, `None` — материал слоя не разрешился
/// ([`super::gpu::PreparedLevel::grid_materials`]).
pub struct GridPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// По слотам: первые четыре по порядку [`GridOverlayLayers::slots`] (`[path, front, joint, land]`), затем [`SLOT_CONTOUR`] (`purewhite`).
    pub layers: [Option<GridLayerSetup<'a>>; 5],
}

pub const SLOT_PATH: usize = 0;
pub const SLOT_FRONT: usize = 1;
pub const SLOT_JOINT: usize = 2;
pub const SLOT_LAND: usize = 3;
/// Пятый слой — контуры видимости ([`ContourStroke`]); гек-центров не потребляет.
const CONTOUR_LAYER: usize = 4;
/// Пятый слот, `purewhite` — белые КОНТУРЫ зон видимости (`sub_443FA0`): отдельный материал `Shaders.sys`
/// (текстура `textures.sys/white.tga`, без `blendfunc`, непрозрачный), отдельный вход ([`ContourStroke`]), но один
/// пасс с четырьмя слоями меток (в оригинале и метки, и конус рисуются «поверх мира»).
pub const SLOT_CONTOUR: usize = 4;

/// Порядок отрисовки `sub_585D60`: `joint -> path -> land -> front`. Условие боя для front (`sub_5C3800() == 0`,
/// то есть В бою) применяет ВЫЗЫВАЮЩИЙ: `GameScene::grid_overlay_layers` вне боя отдаёт пустой
/// [`GridOverlayLayers::front`]. Контур рисуется ПОСЛЕДНИМ: у него другой производитель (конусы видимости), и
/// порядок относительно гексов ни один шипнутый кадр не фиксирует.
pub const DRAW_ORDER: [usize; 5] = [SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT, SLOT_CONTOUR];

/// Ширина квадов контура, мировых единиц. ОТСТУПЛЕНИЕ: выбор порта — примитив `sub_496860` по корпусу не
/// восстановлен, а у D3D-линий ширину в мировых единицах не задать; 0.1 — та же доля гекса (1.0), что у [`ZLIFT`].
pub const CONTOUR_WIDTH: f32 = 0.1;

/// Замкнутый штрих контура (36-вершинный цикл `sub_443FA0`): полилиния, которую [`build_contour_layer`] обводит
/// квадами; НЕЯВНО замкнута (отрезок последней вершины в первую строится всегда, нулевые — вершины 17/18 и 35/0
/// оригинала — пропускаются).
#[derive(Clone, Debug, PartialEq)]
pub struct ContourStroke {
    pub points: Vec<[f32; 3]>,
}

/// Обводит штрихи тонкими квадами: каждый отрезок (включая замыкающий) — два треугольника, перпендикуляр в
/// плоскости XY, высота из самих точек (уже на [`ZLIFT`]). Чистый CPU — шов для тестов. UV — [`hex_uv`]
/// (`purewhite` — один цвет, UV держит формат).
#[must_use]
pub fn build_contour_layer(strokes: &[ContourStroke]) -> (Vec<HexVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    build_contour_layer_into(strokes, &mut vertices, &mut indices);
    (vertices, indices)
}

/// [`build_contour_layer`] в переиспользуемые буферы (как [`build_hex_layer_into`]).
fn build_contour_layer_into(
    strokes: &[ContourStroke],
    vertices: &mut Vec<HexVertex>,
    indices: &mut Vec<u32>,
) {
    vertices.clear();
    indices.clear();
    let half_width = CONTOUR_WIDTH * 0.5;
    for stroke in strokes {
        for pair in 0..stroke.points.len() {
            let start = &stroke.points[pair];
            let end = &stroke.points[(pair + 1) % stroke.points.len()];
            let dx = end[0] - start[0];
            let dy = end[1] - start[1];
            let length = (dx * dx + dy * dy).sqrt();
            // Нулевые отрезки (дубли вершин 17/18 и 35/0 в цикле 443FA0) квада не дают.
            if length <= f32::EPSILON {
                continue;
            }
            let (normal_x, normal_y) = (-dy / length * half_width, dx / length * half_width);
            let base = vertices.len() as u32;
            for (offset_x, offset_y) in [(normal_x, normal_y), (-normal_x, -normal_y)] {
                for point in [start, end] {
                    let vertex = HexVertex {
                        position: [point[0] + offset_x, point[1] + offset_y, point[2]],
                        normal: [0.0, 0.0, 1.0],
                        uv: hex_uv(
                            [point[0] + offset_x, point[1] + offset_y, point[2]],
                            UV_SCALE,
                        ),
                    };
                    vertices.push(vertex);
                }
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
    }
}

/// Полное GPU-состояние одного слоя: свой пайплайн (blend может различаться по материалу, хотя у всех
/// шипнутых `blendfunc blend`), bind group текстуры/сэмплера и пара буферов вершин/индексов, которая РАСТЁТ при
/// [`Self::update`]: число гексов слоя зависит от живого состояния игры (запас хода, позиция бойца).
/// `vertex`/`index` — `None` до первого [`Self::update`] с содержимым.
struct GridLayer {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uv_scale: f32,
    vertex: Option<wgpu::Buffer>,
    vertex_capacity: usize,
    live_vertices: u32,
    index: Option<wgpu::Buffer>,
    index_capacity: usize,
    live_indices: u32,
    /// Переиспользуется между [`Self::update`] ([`build_hex_layer_into`]): неизменная накладка ничего не аллоцирует.
    scratch_vertices: Vec<HexVertex>,
    scratch_indices: Vec<u32>,
    scratch_seen: HashMap<[i64; 3], u32>,
}

impl GridLayer {
    #[allow(clippy::too_many_arguments)]
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        texture_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        setup: &GridLayerSetup<'_>,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let texture = setup.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("grid layer {}", setup.name)),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("grid layer bindings {}", setup.name)),
            layout: texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("grid layer pipeline {}", setup.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HexVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x3,
                        2 => Float32x2,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: setup.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // Обход recon не задаёт (ни у одного из четырёх `.shader` нет `cull`): рисуем обе стороны, не гадая.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                // Тест глубины без записи, как у всех смешиваемых декалей; `ZLIFT` — собственная замена depth bias оригинала.
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            bind_group,
            uv_scale: setup.uv_scale,
            vertex: None,
            vertex_capacity: 0,
            live_vertices: 0,
            index: None,
            index_capacity: 0,
            live_indices: 0,
            scratch_vertices: Vec::new(),
            scratch_indices: Vec::new(),
            scratch_seen: HashMap::new(),
        }
    }

    /// Пересобирает геометрию слоя из `centres` и грузит её, при необходимости сперва вырастив буферы.
    fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, centres: &[[f32; 3]]) {
        build_hex_layer_into(
            centres,
            self.uv_scale,
            &mut self.scratch_vertices,
            &mut self.scratch_indices,
            &mut self.scratch_seen,
        );
        self.upload_scratch(device, queue);
    }

    /// То же для слота контуров ([`build_contour_layer_into`] вместо [`build_hex_layer_into`]).
    fn update_strokes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        strokes: &[ContourStroke],
    ) {
        build_contour_layer_into(
            strokes,
            &mut self.scratch_vertices,
            &mut self.scratch_indices,
        );
        self.upload_scratch(device, queue);
    }

    /// Заливает собранные scratch-буферы в GPU, сперва вырастив их; общий хвост `update`/`update_strokes`.
    fn upload_scratch(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.scratch_vertices.len() > self.vertex_capacity {
            self.vertex_capacity = self.scratch_vertices.len();
            self.vertex = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer vertices"),
                size: (self.vertex_capacity * std::mem::size_of::<HexVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if self.scratch_indices.len() > self.index_capacity {
            self.index_capacity = self.scratch_indices.len();
            self.index = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grid layer indices"),
                size: (self.index_capacity * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        self.live_vertices = self.scratch_vertices.len() as u32;
        self.live_indices = self.scratch_indices.len() as u32;
        if let Some(vertex) = self
            .vertex
            .as_ref()
            .filter(|_| !self.scratch_vertices.is_empty())
        {
            queue.write_buffer(vertex, 0, bytemuck::cast_slice(&self.scratch_vertices));
        }
        if let Some(index) = self
            .index
            .as_ref()
            .filter(|_| !self.scratch_indices.is_empty())
        {
            queue.write_buffer(index, 0, bytemuck::cast_slice(&self.scratch_indices));
        }
    }

    fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.live_indices == 0 {
            return;
        }
        // Оба буфера `Some`: `live_indices > 0` только после `update` с непустым `scratch_indices`, а он их и выделяет.
        let (Some(vertex), Some(index)) = (self.vertex.as_ref(), self.index.as_ref()) else {
            debug_assert!(false, "live_indices > 0 with no allocated buffer");
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.bind_group, &[]);
        let vertex_bytes =
            (self.live_vertices as usize * std::mem::size_of::<HexVertex>()) as wgpu::BufferAddress;
        let index_bytes =
            (self.live_indices as usize * std::mem::size_of::<u32>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, vertex.slice(..vertex_bytes));
        pass.set_index_buffer(index.slice(..index_bytes), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.live_indices, 0, 0..1);
    }

    /// Сколько гексов рисуется сейчас (`live_indices / 12`) для [`GridPass::stats`].
    fn hex_count(&self) -> usize {
        self.live_indices as usize / (FAN.len() * 3)
    }
}

/// Вся тактическая гекс-накладка уровня: до четырёх гекс-слоёв [`GridLayer`] и контурный слой `purewhite`, по слоту с разрешённым материалом.
pub struct GridPass {
    layers: [Option<GridLayer>; 5],
    /// Последние загруженные [`GridOverlayLayers`]: то же содержимое два кадра подряд (обычный случай, `GameScene` кэширует накладку) стоит одно сравнение `PartialEq`, а не пересборку.
    last: Option<GridOverlayLayers>,
    /// То же пропуск по равенству для контурного слота: он меняется независимо от гекс-слоёв (конусы живут сами).
    last_contour: Option<Vec<ContourStroke>>,
}

impl GridPass {
    pub fn create(device: &wgpu::Device, queue: &wgpu::Queue, setup: GridPassSetup<'_>) -> Self {
        let GridPassSetup {
            camera_layout,
            color_format,
            depth_format,
            layers,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid overlay shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid overlay texture layout"),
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
            ],
        });
        // `Repeat`, не `ClampToEdge`: UV — мировая планарная проекция, тайлящая декаль по всему уровню (остальные спрайтовые проходы рисуют один квад).
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grid overlay sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grid overlay pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let built = layers.map(|slot| {
            slot.as_ref().map(|setup| {
                GridLayer::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &texture_layout,
                    &sampler,
                    setup,
                    color_format,
                    depth_format,
                )
            })
        });
        Self {
            layers: built,
            last: None,
            last_contour: None,
        }
    }

    /// Пересобирает и грузит слои с живым материалом из [`GridOverlayLayers`] кадра. Слот без разрешённого
    /// материала — постоянный no-op; no-op целиком, если `layers` равен загруженному прошлым вызовом ([`Self::last`]).
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layers: &GridOverlayLayers,
    ) {
        if self.last.as_ref() == Some(layers) {
            return;
        }
        let centres = layers.slots();
        for (slot, layer) in self.layers.iter_mut().enumerate() {
            if slot == CONTOUR_LAYER {
                // Пятый слой (конусы видимости) гек-центрами НЕ питается: геометрия идёт входом `update_contours`
                // (центры пути рисовали белую заливку поверх карты).
                continue;
            }
            if let Some(layer) = layer.as_mut() {
                layer.update(device, queue, centres[slot]);
            }
        }
        self.last = Some(layers.clone());
    }

    /// Рисует результат последнего [`Self::update`] в порядке `sub_585D60` ([`DRAW_ORDER`]).
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for &slot in &DRAW_ORDER {
            if let Some(layer) = self.layers[slot].as_ref() {
                layer.draw(pass, camera_bind_group);
            }
        }
    }

    /// Заливает слот контуров (`purewhite`) штрихами кадра; контракт как у [`Self::update`].
    pub fn update_contours(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        strokes: &[ContourStroke],
    ) {
        if self.last_contour.as_deref() == Some(strokes) {
            return;
        }
        if let Some(layer) = self.layers[SLOT_CONTOUR].as_mut() {
            layer.update_strokes(device, queue, strokes);
        }
        self.last_contour = Some(strokes.to_vec());
    }

    /// Гексов на слот (`[path, front, joint, land]`), `0` для слота без материала; шов для тестов и диагностики.
    #[must_use]
    pub fn stats(&self) -> [usize; 4] {
        let mut stats = [0usize; 4];
        for (slot, layer) in self.layers.iter().enumerate().take(4) {
            stats[slot] = layer.as_ref().map_or(0, GridLayer::hex_count);
        }
        stats
    }

    /// Сколько ОТРЕЗКОВ контура в слоте `purewhite` (по 2 треугольника, `build_contour_layer`); `0` без материала или при выключенных конусах.
    #[must_use]
    pub fn contour_segments(&self) -> usize {
        self.layers[SLOT_CONTOUR]
            .as_ref()
            .map_or(0, |layer| layer.live_indices as usize / 6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn six_corners_sit_at_the_disassembled_formula() {
        let centre = [10.0, 20.0, 3.0];
        let corners = hex_corners(centre);
        assert_eq!(corners.len(), 6);
        for (k, corner) in corners.iter().enumerate() {
            let theta = (k as f32) * std::f32::consts::FRAC_PI_3;
            let expected = [
                centre[0] - HEX_CORNER_RADIUS * theta.sin(),
                centre[1] + HEX_CORNER_RADIUS * theta.cos(),
                centre[2] + ZLIFT,
            ];
            assert_eq!(*corner, expected, "corner {k}");
        }
        assert!((corners[0][0] - centre[0]).abs() < 1e-6);
        assert!(corners[0][1] > centre[1]);
        assert!((corners[3][0] - centre[0]).abs() < 1e-6);
        assert!(corners[3][1] < centre[1]);
    }

    /// Закрепляет байты `HEX_CORNER_RADIUS`/`ZLIFT` ТОЧНО (`0x3F13CD3A`, `0x3DCCCCCD`, образ PE `0x7079C8`/`0x682D40`) по
    /// битам: прежний литерал `0.577_350_3` (`0x3F13CD3B`, на ULP выше) проходил допуск `1e-6`.
    #[test]
    fn corner_zero_matches_the_disassembled_bits_exactly() {
        let corner0 = hex_corners([0.0, 0.0, 0.0])[0];
        assert_eq!(corner0[0], 0.0);
        assert_eq!(
            corner0[1].to_bits(),
            0x3F13_CD3A,
            "R = 1/sqrt(3) must match sub_585DE0's own .data literal to the bit, got {:#010x}",
            corner0[1].to_bits()
        );
        assert_eq!(
            corner0[2].to_bits(),
            0x3DCC_CCCD,
            "ZLIFT must match the .data literal to the bit, got {:#010x}",
            corner0[2].to_bits()
        );
    }

    #[test]
    fn every_corner_is_lifted_by_zlift_above_its_own_centre() {
        let centre = [0.0, 0.0, 5.0];
        for corner in hex_corners(centre) {
            // Литерал `0.1`, не `ZLIFT`: тест, ловящий мутацию, не должен считать ожидание из мутируемой константы.
            assert!((corner[2] - (centre[2] + 0.1)).abs() < 1e-6);
        }
    }

    #[test]
    fn the_hex_is_one_wide_and_two_r_tall() {
        let corners = hex_corners([0.0, 0.0, 0.0]);
        let min_x = corners.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
        let max_x = corners.iter().map(|c| c[0]).fold(f32::MIN, f32::max);
        let min_y = corners.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
        let max_y = corners.iter().map(|c| c[1]).fold(f32::MIN, f32::max);
        assert!(
            (max_x - min_x - 1.0).abs() < 1e-5,
            "width {}",
            max_x - min_x
        );
        assert!(
            (max_y - min_y - 2.0 * HEX_CORNER_RADIUS).abs() < 1e-5,
            "height {}",
            max_y - min_y
        );
    }

    /// Четыре треугольника должны разбивать ПЛОЩАДЬ шестиугольника без зазора и перекрытия (шнуровка для гекса и
    /// для каждого треугольника [`FAN`]). Сравнение литеральных индексов в
    /// `one_hex_is_six_vertices_and_the_fan_in_original_order` подмену одного индекса (`c4` вместо `c2`) не видит.
    #[test]
    fn the_fans_four_triangles_exactly_cover_the_hexagon_with_no_gap_or_overlap() {
        let corners = hex_corners([1.0, -2.0, 0.5]);
        let xy = |c: [f32; 3]| [c[0], c[1]];

        let mut hexagon_area = 0.0f32;
        for k in 0..6 {
            let a = xy(corners[k]);
            let b = xy(corners[(k + 1) % 6]);
            hexagon_area += a[0] * b[1] - b[0] * a[1];
        }
        hexagon_area = (hexagon_area / 2.0).abs();
        assert!(hexagon_area > 0.5, "sanity: a real hexagon has real area");

        let mut fan_area = 0.0f32;
        for triangle in FAN {
            let [a, b, c] = triangle.map(|index| xy(corners[index]));
            let signed = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]));
            assert!(signed.abs() > 1e-4, "triangle {triangle:?} is degenerate");
            fan_area += signed.abs();
        }
        assert!(
            (fan_area - hexagon_area).abs() < 1e-4,
            "fan area {fan_area} != hexagon area {hexagon_area} -- the fan must partition the \
             hexagon exactly, not overlap or leave a gap"
        );
    }


    #[test]
    fn uv_at_unit_scale_is_x_and_y_over_sqrt_three() {
        let corner = [3.0, 6.0, 0.1];
        let uv = hex_uv(corner, 1.0);
        assert!((uv[0] - 3.0).abs() < 1e-6);
        assert!(
            (uv[1] - 6.0 / 3.0f32.sqrt()).abs() < 1e-5,
            "uv.y = {}",
            uv[1]
        );
    }

    #[test]
    fn uv_scales_linearly_with_the_layer_scale() {
        let corner = [3.0, 6.0, 0.1];
        let unit = hex_uv(corner, 1.0);
        let doubled = hex_uv(corner, 2.0);
        assert!((doubled[0] - unit[0] * 2.0).abs() < 1e-5);
        assert!((doubled[1] - unit[1] * 2.0).abs() < 1e-5);
    }


    #[test]
    fn an_empty_hex_list_builds_empty_buffers() {
        let (vertices, indices) = build_hex_layer(&[], UV_SCALE);
        assert!(vertices.is_empty());
        assert!(indices.is_empty());
    }

    #[test]
    fn one_hex_is_six_vertices_and_the_fan_in_original_order() {
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 12);
        // Литерал, не [`FAN`]: ожидание из проверяемой константы мутирует вместе с ней.
        assert_eq!(
            indices,
            vec![1u32, 5, 0, 1, 4, 5, 1, 3, 4, 1, 2, 3],
            "sub_585DE0's own fan order: (1,5,0) (1,4,5) (1,3,4) (1,2,3)"
        );
        // Позиции вершин сверяются с `hex_corners` напрямую, а не по счёту.
        let corners = hex_corners([0.0, 0.0, 0.0]);
        for (k, vertex) in vertices.iter().enumerate() {
            assert_eq!(vertex.position, corners[k]);
            assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn two_adjacent_hexes_share_exactly_two_vertices() {
        // Два плоских гекса в шаге одного столбца (odd-r `crate::logic::hex`): (0,0,0) и сосед направления 0 (1,0,0) — ровно `1.0`
        // по X, делят ребро. Совпадающие углы — та пара с разбросом ULP из модуля (`0.5000000596` против `0.4999999404`):
        // тест — свидетельство, что `quantize` закрывает зазор при ТЕКУЩЕМ пороге.
        let (vertices, indices) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], UV_SCALE);
        assert_eq!(
            vertices.len(),
            10,
            "6 + 6 - 2 shared corners on the touching edge"
        );
        assert_eq!(indices.len(), 24, "12 indices per hex regardless of dedup");
        // Каждый индекс в пределах дедуплицированного списка.
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
    }

    #[test]
    fn two_hexes_at_different_heights_do_not_dedup_at_all() {
        // «Рельеф не подгоняется»: та же XY-пара, но другой Z у второго гекса, разлёт даже у совпадающего по XY угла. `1.0` —
        // синтетический зазор, настоящий минимум — в `a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup`.
        let (vertices, _) = build_hex_layer(&[[0.0, 0.0, 0.0], [1.0, 0.0, 1.0]], UV_SCALE);
        assert_eq!(vertices.len(), 12, "no shared z means no shared corner");
    }

    /// Порог `quantize` обязан пройти ОБА замера корпуса (модуль): закреплён на НАИМЕНЬШЕМ настоящем зазоре по 31
    /// сеткам (`suburbia.grid`, гексы `(60,41)`/`(60,42)`, `|dz| = 2.399832e-5`). Падение `QUANTIZE_UNITS_PER_WORLD_UNIT`
    /// с `1_000_000.0` до `1_000.0` проходило остальные тесты и заваривало все настоящие склоны уже миллиметра.
    #[test]
    fn a_slope_at_the_corpus_measured_minimum_gap_does_not_dedup() {
        const MEASURED_MINIMUM_GAP: f32 = 2.399832e-5;
        let (vertices, _) = build_hex_layer(
            &[[0.0, 0.0, 0.0], [1.0, 0.0, MEASURED_MINIMUM_GAP]],
            UV_SCALE,
        );
        assert_eq!(
            vertices.len(),
            12,
            "the corpus's smallest measured real slope gap must not be quantized away"
        );
    }

    #[test]
    fn a_repeated_identical_centre_dedupes_down_to_one_hexs_worth_of_vertices() {
        let (vertices, indices) = build_hex_layer(&[[5.0, 5.0, 0.0], [5.0, 5.0, 0.0]], UV_SCALE);
        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 24);
    }

    #[test]
    fn uv_written_into_the_vertex_matches_hex_uv_for_that_corner() {
        let (vertices, _) = build_hex_layer(&[[2.0, -3.0, 0.0]], 1.0);
        for vertex in &vertices {
            assert_eq!(vertex.uv, hex_uv(vertex.position, 1.0));
        }
    }

    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<HexVertex>(), 8 * 4);
    }


    /// ≙ sub_585d60.
    #[test]
    fn draw_order_puts_joint_first_and_front_last_matching_the_original() {
        // Литералы, не `[SLOT_JOINT, SLOT_PATH, SLOT_LAND, SLOT_FRONT]` (ожидание не из проверяемого). Пятый — контур, рисуется
        // последним: производитель — система конусов видимости.
        assert_eq!(DRAW_ORDER, [2, 0, 3, 1, 4]);
        assert_eq!(
            (SLOT_PATH, SLOT_FRONT, SLOT_JOINT, SLOT_LAND, SLOT_CONTOUR),
            (0, 1, 2, 3, 4),
            "the named SLOT_* constants must still mean what DRAW_ORDER's own literal assumes"
        );
    }

    #[test]
    fn grid_overlay_layers_slots_indices_match_the_named_slot_constants() {
        let layers = GridOverlayLayers {
            path: vec![[1.0, 0.0, 0.0]],
            front: vec![[2.0, 0.0, 0.0]],
            joint: vec![[3.0, 0.0, 0.0]],
            land: vec![[4.0, 0.0, 0.0]],
        };
        let slots = layers.slots();
        assert_eq!(slots[SLOT_PATH], &layers.path);
        assert_eq!(slots[SLOT_FRONT], &layers.front);
        assert_eq!(slots[SLOT_JOINT], &layers.joint);
        assert_eq!(slots[SLOT_LAND], &layers.land);
        // Все четыре — различимые одноэлементные списки, перестановка двух слотов нарушит хотя бы одно равенство.
    }


    /// Каждый отрезок полилинии (включая НЕЯВНОЕ замыкание) — ровно 4 вершины и 2 треугольника; нулевые (дубли вершин в цикле 443FA0) — ничего.
    #[test]
    fn a_closed_polyline_strokes_every_segment_including_the_closing_one() {
        // Квадрат: 4 вершины, 4 отрезка с замыканием.
        let stroke = ContourStroke {
            points: vec![
                [0.0, 0.0, 0.1],
                [1.0, 0.0, 0.1],
                [1.0, 1.0, 0.1],
                [0.0, 1.0, 0.1],
            ],
        };
        let (vertices, indices) = build_contour_layer(&[stroke.clone()]);
        assert_eq!(vertices.len(), 16, "4 отрезка по 4 вершины");
        assert_eq!(indices.len(), 24, "4 отрезка по 2 треугольника");

        // Один отрезок, заданный дублированной точкой: короткое замыкание квадов не даёт.
        let degenerate = ContourStroke {
            points: vec![[5.0, 5.0, 0.1], [5.0, 5.0, 0.1], [5.0, 5.0, 0.1]],
        };
        let (vertices, indices) = build_contour_layer(&[degenerate]);
        assert!(vertices.is_empty() && indices.is_empty());
    }

    /// Квад ОБВОДИТ отрезок: центр на отрезке, ширина [`CONTOUR_WIDTH`]. Двухточечный штрих даёт отрезок и обратную
    /// пару (оба ненулевые) — 8 вершин; у настоящего контура `sub_443FA0` замыкающая вершина 35 совпадает с 0 и отсекается epsilon.
    #[test]
    fn a_segment_quad_is_centered_on_the_segment_with_the_port_width() {
        let stroke = ContourStroke {
            points: vec![[0.0, 0.0, 0.1], [10.0, 0.0, 0.1]],
        };
        let (vertices, indices) = build_contour_layer(&[stroke]);
        assert_eq!(vertices.len(), 8, "прямой отрезок + замыкающая пара");
        assert_eq!(indices.len(), 12);
        // Все вершины в полосе y ∈ [-w/2, +w/2], x ∈ [0, 10].
        for vertex in &vertices {
            assert!(vertex.position[0] >= -1e-6 && vertex.position[0] <= 10.0 + 1e-6);
            assert!((vertex.position[1].abs() - CONTOUR_WIDTH * 0.5) <= 1e-6);
            assert!((vertex.position[2] - 0.1).abs() < 1e-6, "высота из точек");
        }
        // Обе стороны полосы представлены (по 4 вершины).
        let above = vertices
            .iter()
            .filter(|vertex| vertex.position[1] > 0.0)
            .count();
        assert_eq!(above, 4);
    }

    /// Настоящий случай 443FA0: замыкающая вершина дублирует первую (нулевая длина) и не рисуется — 36-вершинный контур = 35 отрезков.
    #[test]
    fn the_duplicate_closing_vertex_draws_nothing() {
        let mut points = vec![[1.0, 0.0, 0.1], [2.0, 0.0, 0.1], [1.0, 1.0, 0.1]];
        points.push(points[0]); // вершина 35 ≙ вершина 0
        let stroke = ContourStroke { points };
        let (vertices, indices) = build_contour_layer(&[stroke]);
        assert_eq!(vertices.len(), 12, "3 отрезка, замыкающий нулевой отсечён");
        assert_eq!(indices.len(), 18);
    }
}
