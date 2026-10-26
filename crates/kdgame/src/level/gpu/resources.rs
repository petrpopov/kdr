//! Ресурсы wgpu: раскладки, mip-уровни, текстуры, глубина, цели, отрисовки.

use super::*;

pub(super) struct Layouts {
    pub(super) camera: Arc<wgpu::BindGroupLayout>,
    pub(super) texture: Arc<wgpu::BindGroupLayout>,
    /// Группа прохода двух текстур ([`ShaderKind::FoldedPair`]): база 0/1 и слой второй стадии 2/3 — всегда четыре привязки, есть атлас у уровня или нет.
    pub(super) pair: Arc<wgpu::BindGroupLayout>,
    pub(super) draw: Arc<wgpu::BindGroupLayout>,
}

impl Layouts {
    /// `lightmapped` добавляет атлас-текстуру и сэмплер в группу на базовую текстуру, чтобы шейдер умножения достигал обеих карт без четвёртой bind group.
    pub(super) fn new(device: &wgpu::Device, lightmapped: bool) -> Self {
        let camera = shared(device, "level:layout:camera", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("level camera layout"),
                // Виден и фрагментному: диагностика `KDR_DEBUG_LIGHTMAP_ONLY` ([`LightmapDebug`]) едет в этом uniform и читается во фрагментной стадии.
                entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
            })
        });
        let mut texture_entries = vec![texture_entry(0), sampler_entry(1)];
        if lightmapped {
            texture_entries.push(texture_entry(2));
            texture_entries.push(sampler_entry(3));
        }
        let texture = shared(
            device,
            &format!("level:layout:texture:{lightmapped}"),
            || {
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("level texture layout"),
                    entries: &texture_entries,
                })
            },
        );
        let pair = shared(device, "level:layout:pair", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("level texture pair layout"),
                entries: &[
                    texture_entry(0),
                    sampler_entry(1),
                    texture_entry(2),
                    sampler_entry(3),
                ],
            })
        });
        // Фрагментный шейдер теперь читает ещё `draw.alpha_ref`/`draw.lightmap_enable`.
        let draw = shared(device, "level:layout:draw", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("level draw layout"),
                entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
            })
        });
        Self {
            camera,
            texture,
            pair,
            draw,
        }
    }
}

pub(super) fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub(super) fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub(super) fn uniform_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// View атласа + сэмплер, добавляемые в каждую bind group базовой текстуры, когда лайтмапы активны.
pub(super) struct LightmapBinding<'a> {
    pub(super) view: &'a wgpu::TextureView,
    pub(super) sampler: &'a wgpu::Sampler,
}

/// Один дополнительный mip-уровень, готовый к загрузке: размеры плюс плотно упакованные байты RGBA8, независимо от того, из поставочной цепочки DDS он или из собственной сгенерированной (после [`mip_upload_levels`] два источника отсюда неотличимы). Байты заимствованы у текстуры: цепочка не копируется.
pub(super) struct MipUploadLevel<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: &'a [u8],
}

/// Разрешает mip-цепочку уровня 0: `nomipmap` грузит один уровень; иначе предпочитает собственные поставочные mip-уровни DDS из `decoded` сгенерированной цепочке, где они есть (оригинал грузил именно их); вручную цепочку генерирует, только когда поставочных нет ([`DecodedTexture::generated_mips`]: считается один раз и лежит в самой текстуре, обрыв на первом расхождении с размерами wgpu — в [`crate::level::mipmap::wgpu_mip_chain`]). Возвращает уровни ПОСЛЕ уровня 0 — `decoded.rgba`/`width`/`height` остаются самим уровнем 0, его вызывающий грузит отдельно.
pub(super) fn mip_upload_levels(
    decoded: &DecodedTexture,
    no_mipmap: bool,
) -> Vec<MipUploadLevel<'_>> {
    if no_mipmap {
        return Vec::new();
    }
    let levels = if decoded.shipped_mips.is_empty() {
        decoded.generated_mips()
    } else {
        decoded.shipped_mips.as_slice()
    };
    levels
        .iter()
        .map(|mip| MipUploadLevel {
            width: mip.width,
            height: mip.height,
            rgba: &mip.rgba,
        })
        .collect()
}

/// Уровни mip ПОСЛЕ нулевого для прохода вне `gpu` (частицы): та же цепочка и то же ограничение, что у текстур уровня, как кортежи `(ширина, высота, RGBA8)` с заимствованными байтами. Оригинал строит цепочку для любой текстуры (`system.video.mipmap` = -1, {ПСК sub_4B4560}), а фильтры стадии 0 — трилинейные ({ПСК sub_402790}).
pub(in crate::level) fn texture_extra_mips(decoded: &DecodedTexture) -> Vec<(u32, u32, &[u8])> {
    let mut levels = mip_upload_levels(decoded, false);
    let keep = bounded_mip_level_count(decoded.width, decoded.height, levels.len())
        .map_or(1, |(count, _)| count);
    levels.truncate((keep - 1) as usize);
    levels
        .into_iter()
        .map(|level| (level.width, level.height, level.rgba))
        .collect()
}

/// Ограничивает полное число mip-уровней текстуры (1 базовый + `extra_levels`) тем, что wgpu реально примет для базового уровня `width`×`height`: `floor(log2(max(width, height))) + 1` — точка, где повторное деление достигает 1×1 и мельче делить нечего (совпадает с собственной проверкой `wgpu::TextureDescriptor::mip_level_count`).
///
/// Раньше `1 + extra_levels.len()` ничем не ограничивалось: битый или враждебный `dwMipMapCount` поставочного DDS (например, `15` над базой 512×512, чья допустимая цепочка — только 10 уровней; `dds.rs` зажимает заявленное число в `[1, 32]`, а не по тому, что поддерживают эти размеры) мог запросить больше уровней, чем разрешает wgpu. Тогда wgpu отдаёт `CreateTextureError::InvalidMipLevelCount` обработчику неперехваченных ошибок, а поскольку боевой путь рендера (`GameScene::render` -> `GpuLevel::create`) не ставит error scope вокруг создания текстур, это **роняет процесс** на недоверенных поставочных данных — чего этот крейт делать не должен. Возвращает ограниченное число и, при усечении, диагностику «запрошено против использовано» (конвенция крейта: диагностики вместо молчаливых откатов и паник).
pub(super) fn bounded_mip_level_count(
    width: u32,
    height: u32,
    extra_levels: usize,
) -> Result<(u32, Option<String>), GpuError> {
    let requested = 1u32
        .checked_add(
            u32::try_from(extra_levels).map_err(|_| GpuError::ArithmeticOverflow {
                resource: "mip level count",
            })?,
        )
        .ok_or(GpuError::ArithmeticOverflow {
            resource: "mip level count",
        })?;
    // `max_dim.max(1)` держит определённость для случая нулевого размера (его отвергают в другом месте), а не считает `leading_zeros()` от `0`, что иначе объявило бы 32 допустимых уровня у текстуры, у которой их нет.
    let max_dim = width.max(height).max(1);
    let max_allowed = u32::BITS - max_dim.leading_zeros();
    if requested > max_allowed {
        Ok((
            max_allowed,
            Some(format!(
                "{width}x{height} texture requests {requested} mip levels but only \
                 {max_allowed} are valid for these dimensions; truncating"
            )),
        ))
    } else {
        Ok((requested, None))
    }
}

/// Заливает текстуру на видеокарту: проверка размеров, базовый уровень и mip-цепочка. Возвращает текстуру и оценку её байт (для бюджета кеша).
pub(super) fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    key: &str,
    decoded: &DecodedTexture,
    no_mipmap: bool,
    limits: &wgpu::Limits,
) -> Result<(wgpu::Texture, usize), GpuError> {
    validate_texture_for_limits("GPU texture", decoded, limits)?;
    let mut extra_levels = mip_upload_levels(decoded, no_mipmap);
    let (mip_level_count, truncation_diagnostic) =
        bounded_mip_level_count(decoded.width, decoded.height, extra_levels.len())?;
    if let Some(message) = truncation_diagnostic {
        eprintln!("kdrport gpu texture {key:?}: {message}");
    }
    // `mip_level_count` только УМЕНЬШАЕТ `1 + extra_levels.len()` выше (никогда не увеличивает), так что `mip_level_count - 1` не превышает `extra_levels.len()`.
    extra_levels.truncate((mip_level_count - 1) as usize);
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level RGBA8 texture"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Гамма-кодированные 8-битные байты, сырыми до самой (тоже не-sRGB) промежуточной цели рендера — решение о пространстве смешивания: оригинал — устройство с фиксированным конвейером, смешивающее 8-битные гамма-кодированные байты кадра напрямую. Каждый дополнительный mip-уровень грузится так же: сырые гамма-кодированные байты, без линеаризации (почему сгенерированные уровни усредняются в гамма-пространстве — `super::mipmap`), а поставочный уровень DDS — то, что уже было в файле.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    for (index, level) in extra_levels.iter().enumerate() {
        // `index + 1` на практике не приближается к `u32::MAX` (ограничен `mip_level_count` выше, а тот — `MAX_MIP_LEVELS`/глубиной `log2` сгенерированной цепочки), но это держит установку крейта «без паник на путях данных» вместо непроверенного приведения.
        let mip_level = u32::try_from(index + 1).map_err(|_| GpuError::ArithmeticOverflow {
            resource: "mip level index",
        })?;
        let level_bytes_per_row = rgba8_bytes_per_row(level.width)?;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            level.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(level_bytes_per_row),
                rows_per_image: Some(level.height),
            },
            wgpu::Extent3d {
                width: level.width,
                height: level.height,
                depth_or_array_layers: 1,
            },
        );
    }
    let bytes = decoded.rgba.len()
        + extra_levels
            .iter()
            .map(|level| level.rgba.len())
            .sum::<usize>();
    Ok((texture, bytes))
}

/// Связывает залитую текстуру с сэмплерами и (если есть) атласом лайтмапа: две bind group, wrap и clamp.
#[allow(clippy::too_many_arguments)]
pub(super) fn bind_texture(
    device: &wgpu::Device,
    cached: Arc<CachedTexture>,
    sampler: &wgpu::Sampler,
    clamp_sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    lightmap: Option<&LightmapBinding<'_>>,
) -> GpuTexture {
    // Дескриптор view по умолчанию покрывает каждый загруженный mip-уровень (`base_mip_level: 0`, `mip_level_count: None` = «все оставшиеся»), поэтому трилинейные сэмплеры выше действительно могут сэмплировать по ним.
    let view = cached.texture.create_view(&Default::default());
    let build_bind_group = |label: &str, base_sampler: &wgpu::Sampler| {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(base_sampler),
            },
        ];
        if let Some(lightmap) = lightmap {
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(lightmap.view),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(lightmap.sampler),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &entries,
        })
    };
    let wrap_bind_group = build_bind_group("level texture (wrap)", sampler);
    let clamp_bind_group = build_bind_group("level texture (clamp)", clamp_sampler);
    GpuTexture {
        view,
        _texture: cached,
        wrap_bind_group,
        clamp_bind_group,
    }
}

/// Текстура пула уровня: из кеша запуска, если эта же декодированная текстура уже залита (прошлая карта, тела, частицы), иначе заливается и запоминается. `shared` — владелец `decoded`: без него запись в кеше невозможна (адрес не защищён), текстура заливается как раньше.
#[allow(clippy::too_many_arguments)]
pub(super) fn create_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    key: &str,
    decoded: &DecodedTexture,
    shared: Option<&Arc<DecodedTexture>>,
    no_mipmap: bool,
    sampler: &wgpu::Sampler,
    clamp_sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmap: Option<&LightmapBinding<'_>>,
) -> Result<GpuTexture, GpuError> {
    let make = || upload_texture(device, queue, key, decoded, no_mipmap, limits);
    let cached = match shared {
        Some(source) => cache::texture(device, source, no_mipmap, make)?,
        None => {
            let (texture, bytes) = make()?;
            CachedTexture::uncached(texture, bytes)
        }
    };
    Ok(bind_texture(
        device,
        cached,
        sampler,
        clamp_sampler,
        layout,
        lightmap,
    ))
}

/// Для тел и частиц, у которых нет своей записи пула: заливает и запоминает текстуру заранее, чтобы проход нашёл её в кеше ([`cache::find`]) вместо второй заливки того же массива. Одноуровневый вариант (`nomipmap`) для тел, вариант с mip-уровнями для частиц. Ошибка заливки не фатальна: проход зальёт сам, как раньше.
pub(in crate::level) fn preload_shared_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    key: &str,
    source: &Arc<DecodedTexture>,
    want_mips: bool,
) {
    if cache::find(device, source, want_mips).is_some() {
        return;
    }
    let limits = device.limits();
    let _ = cache::texture(device, source, !want_mips, || {
        upload_texture(device, queue, key, source, !want_mips, &limits)
    });
}

/// Загружает декодированную текстуру без собственной bind group; атлас упомянут в каждой bind group базовой текстуры.
pub(super) fn create_plain_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    decoded: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<wgpu::Texture, GpuError> {
    validate_texture_for_limits("lightmap atlas", decoded, limits)?;
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level lightmap atlas"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // То же решение о пространстве смешивания, что у базовой текстуры выше: сырые гамма-кодированные байты.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    Ok(texture)
}

/// Что нужно [`create_draw`], чтобы собрать группу прохода двух текстур: текстуры пула, сэмплеры и атлас.
pub(super) struct PairSources<'a> {
    pub(super) layout: &'a wgpu::BindGroupLayout,
    pub(super) textures: &'a [GpuTexture],
    pub(super) repeat: &'a wgpu::Sampler,
    pub(super) clamp: &'a wgpu::Sampler,
    pub(super) lightmap: Option<&'a LightmapBinding<'a>>,
}

impl PairSources<'_> {
    /// Группа `(база, слой)`; `None`, если слою-атласу не с чем сэмплировать (у уровня нет атласа) или индекс вне пула.
    fn bind_group(
        &self,
        device: &wgpu::Device,
        stage: &PreparedStage,
        second: &SecondLayer,
    ) -> Option<wgpu::BindGroup> {
        let StageSource::Texture(base) = stage.source else {
            return None;
        };
        let sampler = |clamp: bool| if clamp { self.clamp } else { self.repeat };
        let (second_view, second_sampler) = match second.source {
            StageSource::Texture(index) => (&self.textures.get(index)?.view, sampler(second.clamp)),
            StageSource::Lightmap => {
                let lightmap = self.lightmap?;
                (lightmap.view, lightmap.sampler)
            }
        };
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level texture pair"),
            layout: self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.textures.get(base)?.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler(stage.clamp)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(second_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(second_sampler),
                },
            ],
        }))
    }
}

/// Склеивает куски байт в ОДИН буфер (каждый кусок с выравниванием 4) и возвращает участки по порядку. Один буфер вместо сотен: создание буфера на видеокарте стоит заметно дороже копирования байт.
fn pack_buffer(
    device: &wgpu::Device,
    label: &str,
    usage: wgpu::BufferUsages,
    parts: &[&[u8]],
) -> Vec<BufferRange> {
    // Каждый кусок занимает не меньше 4 байт: пустой участок wgpu не принимает, а прежний буфер пустого draw тоже был не меньше 4.
    let align = |value: u64| value.div_ceil(4).max(1) * 4;
    let total = parts
        .iter()
        .map(|part| align(part.len() as u64))
        .sum::<u64>()
        .max(4);
    let buffer = Arc::new(device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: total,
        usage,
        mapped_at_creation: true,
    }));
    let mut ranges = Vec::with_capacity(parts.len());
    {
        let mut view = buffer
            .slice(..)
            .get_mapped_range_mut()
            .expect("буфер отображён");
        let mut offset = 0u64;
        for part in parts {
            let size = part.len() as u64;
            view.slice(offset as usize..(offset + size) as usize)
                .copy_from_slice(part);
            ranges.push(BufferRange {
                buffer: Arc::clone(&buffer),
                offset,
                size: align(size),
            });
            offset += align(size);
        }
    }
    buffer.unmap();
    ranges
}

/// Вершинные и индексные участки для `draws`: два общих буфера на всех. Предел размера буфера устройства — откат на отдельную пару буферов на draw.
pub(super) fn create_draw_buffers(
    device: &wgpu::Device,
    draws: &[&PreparedDraw],
    limits: &wgpu::Limits,
) -> Result<Vec<(BufferRange, BufferRange)>, GpuError> {
    for draw in draws {
        validate_draw_for_limits(draw, limits)?;
    }
    let vertices: Vec<&[u8]> = draws
        .iter()
        .map(|draw| bytemuck::cast_slice(&draw.vertices[..]))
        .collect();
    let indices: Vec<&[u8]> = draws
        .iter()
        .map(|draw| bytemuck::cast_slice(&draw.indices[..]))
        .collect();
    let padded = |parts: &[&[u8]]| {
        parts
            .iter()
            .map(|part| (part.len() as u64).div_ceil(4).max(1) * 4)
            .sum::<u64>()
    };
    if padded(&vertices).max(padded(&indices)) > limits.max_buffer_size {
        // Не влезает в один буфер: по паре на draw, как раньше.
        return Ok(vertices
            .iter()
            .zip(&indices)
            .map(|(vertex, index)| {
                let vertex = pack_buffer(
                    device,
                    "level vertices",
                    wgpu::BufferUsages::VERTEX,
                    &[vertex],
                )
                .remove(0);
                let index =
                    pack_buffer(device, "level indices", wgpu::BufferUsages::INDEX, &[index])
                        .remove(0);
                (vertex, index)
            })
            .collect());
    }
    let vertex_ranges = pack_buffer(
        device,
        "level vertices",
        wgpu::BufferUsages::VERTEX,
        &vertices,
    );
    let index_ranges = pack_buffer(device, "level indices", wgpu::BufferUsages::INDEX, &indices);
    Ok(vertex_ranges.into_iter().zip(index_ranges).collect())
}

/// Один draw с собственной парой буферов (пересборка добавляет единицы draw, общий буфер им не нужен).
pub(super) fn create_draw(
    device: &wgpu::Device,
    draw: &PreparedDraw,
    layout: &wgpu::BindGroupLayout,
    pair: &PairSources<'_>,
    limits: &wgpu::Limits,
    lightmapped: bool,
    uniforms: &mut StageUniforms,
) -> Result<GpuDraw, GpuError> {
    let buffers = create_draw_buffers(device, &[draw], limits)?
        .pop()
        .expect("один draw — одна пара участков");
    create_draw_with_buffers(device, draw, buffers, layout, pair, lightmapped, uniforms)
}

/// [`create_draw`] с готовыми участками буферов: остаётся то, что делит общее состояние (юниформы стадий, привязки).
pub(super) fn create_draw_with_buffers(
    device: &wgpu::Device,
    draw: &PreparedDraw,
    (vertex, index): (BufferRange, BufferRange),
    layout: &wgpu::BindGroupLayout,
    pair: &PairSources<'_>,
    lightmapped: bool,
    uniforms: &mut StageUniforms,
) -> Result<GpuDraw, GpuError> {
    let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
    let front_face = effective_front_face(draw.floor, draw.polarity);
    let mut stages = Vec::with_capacity(draw.stages.len());
    for stage in &draw.stages {
        // `nolightmap` подаёт нейтральное гамма-значение вместо второй перестановки конвейера — осмысленно только для свёрнутого конвейера, остальные шейдеры поле игнорируют. `draw.folds_lightmap` истинно ровно для единственной [`PreparedStage`], которую несёт унаследованный draw.
        let lightmap_enable = if !draw.folds_lightmap || draw.state.lightmapped {
            1.0
        } else {
            0.0
        };
        // Значение при создании — неанимированное: цепочка из одних `scale` от часов не зависит и пишется здесь раз и навсегда; `GpuLevel::render` пересчитывает и переписывает ячейку каждый кадр для draw'а [`Floor::Sky`] или стадии с [`PreparedStage::has_per_frame_animation`] ДО первого настоящего draw-вызова любого кадра (общие буферы — [`StageUniforms`]).
        let uniform = uniforms.alloc(
            device,
            &DrawUniform::for_stage(draw.model, stage, lightmap_enable, 0.0),
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level stage transform"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.binding(&uniform),
            }],
        });
        let texture = match stage.source {
            StageSource::Texture(index) => index,
            // Обычная стадия `$lightmap` общего многопроходного draw собственной именованной текстуры не имеет: её bind group нужен только атлас (привязки 2/3), он есть в bind group каждой текстуры лайтмапленного уровня, так что подходит любой допустимый индекс текстуры. Берётся собственная основная текстура draw'а, а не произвольная.
            StageSource::Lightmap => draw.texture,
        };
        stages.push(GpuStageDraw {
            texture,
            clamp: stage.clamp,
            pipeline_key: pipeline_key_for_stage(
                stage,
                draw.folds_lightmap,
                lightmapped,
                cull,
                front_face,
                draw.floor,
            ),
            uniform,
            bind_group,
            pair_bind_group: stage
                .second
                .as_ref()
                .and_then(|second| pair.bind_group(device, stage, second)),
        });
    }
    Ok(GpuDraw {
        vertex,
        index,
        indices: draw.indices.len() as u32,
        transparent: draw_is_transparent(&draw.state, &draw.stages),
        floor: draw.floor,
        stages,
        local_box: local_box(draw),
    })
}

/// Ящик локальных вершин draw'а для отсечения; `None`, если отсекать нельзя: небо ездит за камерой, пустая геометрия или нечисловая вершина.
fn local_box(draw: &PreparedDraw) -> Option<(Vec3, Vec3)> {
    if draw.floor == Floor::Sky || draw.vertices.is_empty() {
        return None;
    }
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for vertex in &draw.vertices {
        let position = Vec3::from_array(vertex.position);
        if !position.is_finite() {
            return None;
        }
        low = low.min(position);
        high = high.max(position);
    }
    Some((low, high))
}

pub(super) fn create_depth(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<Depth, GpuError> {
    require_limit(
        "depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        // `TEXTURE_BINDING`: YOLO «современные взрывы» читают глубину сцены для мягкого края ([`super::modern_fx`]).
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(Depth {
        _texture: texture,
        view,
    })
}

/// Собственная промежуточная цель рендера уровня: всегда [`LEVEL_COLOR_FORMAT`], меняет размер вместе с [`create_depth`].
pub(super) fn create_color_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<ColorTarget, GpuError> {
    require_limit(
        "level color target width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "level color target height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level color target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LEVEL_COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(ColorTarget {
        _texture: texture,
        view,
    })
}
