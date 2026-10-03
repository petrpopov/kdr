//! Ресурсы wgpu: раскладки, mip-уровни, текстуры, глубина, цели, отрисовки.

use super::*;

pub(super) struct Layouts {
    pub(super) camera: wgpu::BindGroupLayout,
    pub(super) texture: wgpu::BindGroupLayout,
    pub(super) draw: wgpu::BindGroupLayout,
}

impl Layouts {
    /// `lightmapped` adds the atlas texture + sampler to the per-base-texture group, so the
    /// multiply shader reaches both maps without a fourth bind group.
    pub(super) fn new(device: &wgpu::Device, lightmapped: bool) -> Self {
        let camera = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level camera layout"),
            // Fragment-visible too: the `KDR_DEBUG_LIGHTMAP_ONLY` diagnostic
            // ([`LightmapDebug`]) rides in this uniform and is read in the fragment stage.
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let mut texture_entries = vec![texture_entry(0), sampler_entry(1)];
        if lightmapped {
            texture_entries.push(texture_entry(2));
            texture_entries.push(sampler_entry(3));
        }
        let texture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level texture layout"),
            entries: &texture_entries,
        });
        // The fragment shader now also reads `draw.alpha_ref`/`draw.lightmap_enable`.
        let draw = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level draw layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        Self {
            camera,
            texture,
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

/// The atlas view + sampler appended to every base-texture bind group when lightmaps are active.
pub(super) struct LightmapBinding<'a> {
    pub(super) view: &'a wgpu::TextureView,
    pub(super) sampler: &'a wgpu::Sampler,
}

/// One additional mip level ready to upload: dimensions plus tightly-packed RGBA8 bytes,
/// regardless of whether it came from a shipped DDS chain or this port's own generated one (M2.7
/// item 2 -- [`mip_upload_levels`] is what makes the two sources look identical from here on).
pub(super) struct MipUploadLevel {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
}

/// Resolves level 0's mip chain (M2.7 item 2): `nomipmap` uploads a single level; otherwise
/// prefers `decoded`'s own shipped DDS mip levels over a generated chain where they exist ("prefer
/// the shipped mips over generated ones where they exist" -- that is what the original loaded);
/// only generates a chain by hand when there is nothing shipped to use instead. Returns the levels
/// AFTER level 0 -- `decoded.rgba`/`width`/`height` remain level 0 itself, uploaded separately by
/// the caller.
pub(super) fn mip_upload_levels(decoded: &DecodedTexture, no_mipmap: bool) -> Vec<MipUploadLevel> {
    if no_mipmap {
        return Vec::new();
    }
    if !decoded.shipped_mips.is_empty() {
        return decoded
            .shipped_mips
            .iter()
            .map(|mip| MipUploadLevel {
                width: mip.width,
                height: mip.height,
                rgba: mip.rgba.clone(),
            })
            .collect();
    }
    crate::level::mipmap::generate_mip_chain(decoded.width, decoded.height, &decoded.rgba)
        .into_iter()
        .enumerate()
        // The generated chain halves by rounding UP, because that is what the original's own
        // generator does (`sub_4F5870` @ `0x4F5870`); wgpu, like every modern API, defines mip
        // level N of a texture as `max(1, base >> N)` -- rounding DOWN -- and rejects a
        // `write_texture` whose extent does not match. The two agree for every power-of-two
        // texture (which is all the original's D3D7 hardware could sample anyway), and diverge
        // from the first odd dimension onward for anything else. Rather than resample the
        // original's levels into wgpu's sizes (which would upload data the original never
        // produced), stop the chain at that first divergence: the base level is always uploaded,
        // and a non-power-of-two texture simply gets a shorter chain here.
        .take_while(|(index, mip)| {
            let shift = u32::try_from(*index + 1).unwrap_or(u32::BITS);
            let expected = |size: u32| size.checked_shr(shift).unwrap_or(0).max(1);
            mip.width == expected(decoded.width) && mip.height == expected(decoded.height)
        })
        .map(|(_, mip)| MipUploadLevel {
            width: mip.width,
            height: mip.height,
            rgba: mip.rgba,
        })
        .collect()
}

/// Bounds a texture's total mip level count (1 base level + `extra_levels`) to what wgpu will
/// actually accept for a `width`x`height` base level: `floor(log2(max(width, height))) + 1`, the
/// point at which repeated halving reaches 1x1 and there is nothing smaller left to mip into
/// (matches `wgpu::TextureDescriptor::mip_level_count`'s own validation).
///
/// Review finding: nothing bounded `1 + extra_levels.len()` against this before -- a malformed or
/// hostile shipped DDS `dwMipMapCount` (e.g. `15` declared over a 512x512 base, whose valid chain
/// is only 10 levels; `dds.rs` clamps the declared count to `[1, 32]`, not to what these
/// dimensions actually support) could request more levels than wgpu allows. wgpu then returns
/// `CreateTextureError::InvalidMipLevelCount` to its uncaptured-error handler, and since the
/// production render path (`GameScene::render` -> `GpuLevel::create`) never pushes an error scope
/// around texture creation, that **panics the process** on untrusted shipped data -- which this
/// crate is documented not to do. Returns the bounded count and, when it had to truncate, a
/// diagnostic describing what was requested vs used (this crate's "diagnostics rather than silent
/// fallbacks/panics" convention).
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
    // `max_dim.max(1)` keeps this well-defined for the (already-rejected-elsewhere) zero-dimension
    // case rather than computing `leading_zeros()` of `0`, which would otherwise claim 32 valid
    // levels for a texture that has none.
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

#[allow(clippy::too_many_arguments)]
pub(super) fn create_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    key: &str,
    decoded: &DecodedTexture,
    no_mipmap: bool,
    sampler: &wgpu::Sampler,
    clamp_sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmap: Option<&LightmapBinding<'_>>,
) -> Result<GpuTexture, GpuError> {
    validate_texture_for_limits("GPU texture", decoded, limits)?;
    let mut extra_levels = mip_upload_levels(decoded, no_mipmap);
    let (mip_level_count, truncation_diagnostic) =
        bounded_mip_level_count(decoded.width, decoded.height, extra_levels.len())?;
    if let Some(message) = truncation_diagnostic {
        eprintln!("kdr gpu texture {key:?}: {message}");
    }
    // `mip_level_count` only ever DECREASES `1 + extra_levels.len()` above (never increases it),
    // so `mip_level_count - 1` never exceeds `extra_levels.len()`.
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
        // Gamma-encoded 8-bit bytes, kept raw all the way to the (also non-sRGB) intermediate
        // render target -- the blending-space decision this milestone made: the original is a
        // fixed-function device blending 8-bit gamma-encoded framebuffer bytes directly. Every
        // additional mip level (M2.7 item 2) is uploaded the same way: raw gamma-encoded bytes,
        // never linearized -- `super::mipmap`'s own doc comment explains why generated levels are
        // averaged in gamma space, and a shipped DDS level is whatever the file already had.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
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
        // `index + 1` never approaches `u32::MAX` in practice (bounded by `mip_level_count`
        // above, itself bounded by `MAX_MIP_LEVELS`/a generated chain's `log2` depth), but this
        // keeps the crate's panic-free-on-data-paths posture instead of an unchecked cast.
        let mip_level = u32::try_from(index + 1).map_err(|_| GpuError::ArithmeticOverflow {
            resource: "mip level index",
        })?;
        let level_bytes_per_row = rgba8_bytes_per_row(level.width)?;
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level.rgba,
            wgpu::ImageDataLayout {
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
    // The default view descriptor covers every uploaded mip level (`base_mip_level: 0`,
    // `mip_level_count: None` = "all remaining"), so the trilinear samplers above can actually
    // sample across them.
    let view = texture.create_view(&Default::default());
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
    Ok(GpuTexture {
        _texture: texture,
        wrap_bind_group,
        clamp_bind_group,
    })
}

/// Upload a decoded texture with no bind group of its own; the atlas is referenced by every
/// base-texture bind group instead.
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
        // Same blending-space decision as the base texture above: raw gamma-encoded bytes.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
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

pub(super) fn create_draw(
    device: &wgpu::Device,
    draw: &PreparedDraw,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmapped: bool,
) -> Result<GpuDraw, GpuError> {
    validate_draw_for_limits(draw, limits)?;
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level vertices"),
        contents: bytemuck::cast_slice(&draw.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level indices"),
        contents: bytemuck::cast_slice(&draw.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
    let front_face = effective_front_face(draw.floor, draw.polarity);
    let mut stages = Vec::with_capacity(draw.stages.len());
    for stage in &draw.stages {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("level stage transform"),
            contents: bytemuck::bytes_of(&DrawUniform {
                model: draw.model,
                uv_scale: stage.uv_scale,
                // Design doc §3: no alphaFunc, or an unmodeled spelling, disables the discard.
                alpha_ref: stage.alpha_test.unwrap_or(-1.0),
                // Design doc §4: `nolightmap` feeds the neutral gamma-space value instead of
                // adding a second pipeline permutation -- only meaningful for the folded pipeline;
                // every other shader ignores this field. `draw.folds_lightmap` is true for exactly
                // the single [`PreparedStage`] a legacy draw carries.
                lightmap_enable: if !draw.folds_lightmap || draw.state.lightmapped {
                    1.0
                } else {
                    0.0
                },
                // The create-time value for BOTH of these is always the non-animated
                // default -- `GpuLevel::render` recomputes and rewrites them every frame for a
                // [`Floor::Sky`] draw or a stage with [`PreparedStage::has_per_frame_animation`]
                // BEFORE the first real draw call of any given frame, so what is written here is
                // never actually sampled for those stages; it only stays live, as-is, for the
                // (overwhelmingly common) stages that are neither.
                tex_transform: IDENTITY_MAT4,
                color_multiplier: [1.0, 1.0, 1.0, 1.0],
            }),
            // `COPY_DST` (unused before M2.5's `Floor::Sky` fix) lets `GpuLevel::render` rewrite
            // this uniform every frame -- for a [`Floor::Sky`] draw's `model` field so its cube
            // stays centered on the current camera position, and for any stage's
            // `tex_transform`/`color_multiplier` if it carries dynamic `rgbGen`/`alphaGen`/`tcMod`
            // state. Every other draw's uniform is written once, here, and never again, so this
            // costs those draws nothing.
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level stage transform"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let texture = match stage.source {
            StageSource::Texture(index) => index,
            // Design doc §3: an ordinary `$lightmap` stage of a general multipass draw has no
            // named texture of its own -- its bind group only needs the atlas (bindings 2/3),
            // present in every texture's bind group for a lightmapped level, so any valid texture
            // index works. Reuse the draw's own primary texture rather than picking arbitrarily.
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
        });
    }
    Ok(GpuDraw {
        vertex,
        index,
        indices: draw.indices.len() as u32,
        transparent: draw_is_transparent(&draw.state, &draw.stages),
        floor: draw.floor,
        stages,
    })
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(Depth {
        _texture: texture,
        view,
    })
}

/// The level's own intermediate render target (design doc's blending-space decision): always
/// [`LEVEL_COLOR_FORMAT`], resized alongside [`create_depth`].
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
