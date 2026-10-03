//! Проверки подготовленного уровня и пределов устройства (`PreparedLevel::validate`, `validate_*`).

use super::*;

impl PreparedLevel {
    /// Validates externally assembled public packets before creating GPU resources.
    pub fn validate(&self) -> Result<(), GpuError> {
        if !self
            .bounds
            .axes
            .iter()
            .chain(self.bounds.half.iter())
            .chain(self.bounds.center.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteBounds);
        }
        if self.textures.len() != self.texture_keys.len() {
            return Err(GpuError::ResourceMismatch);
        }
        for (key, texture) in self.texture_keys.iter().zip(self.textures.iter()) {
            validate_texture(key, texture)?;
        }
        // Checked here rather than only in `with_particles`, because `merge` and struct-update
        // syntax can both produce a level whose systems and material list came from different
        // halves -- an out-of-range index would then be an out-of-bounds index in the pass.
        for placed in self.particles.iter() {
            if placed.material >= self.particle_materials.len() {
                return Err(GpuError::ParticleMaterialReference {
                    system: placed.system_name.clone(),
                    material: placed.material,
                    materials: self.particle_materials.len(),
                });
            }
        }
        // Checked here (not only in `with_characters`) for the same reason as particles above:
        // `merge`/struct-update syntax can assemble a kind whose mesh and material list came from
        // different sources, or a character naming a kind index or texture index nothing backs.
        for (kind_index, kind) in self.character_kinds.iter().enumerate() {
            let pieces = kind.mesh.pieces().len();
            if kind.materials.len() != pieces {
                return Err(GpuError::CharacterKindMaterialCount {
                    kind: kind_index,
                    pieces,
                    materials: kind.materials.len(),
                });
            }
            for material in &kind.materials {
                if material.texture >= self.textures.len() {
                    return Err(GpuError::CharacterTextureReference {
                        kind: kind_index,
                        texture: material.texture,
                        textures: self.textures.len(),
                    });
                }
            }
        }
        for (character_index, character) in self.characters.iter().enumerate() {
            if character.kind >= self.character_kinds.len() {
                return Err(GpuError::CharacterKindReference {
                    character: character_index,
                    kind: character.kind,
                    kinds: self.character_kinds.len(),
                });
            }
            // Checked for the same reason `kind` is: a held prop names an entry of the SAME kind
            // list, and `merge`/struct-update syntax can leave that index pointing past its end.
            if let Some(held) = character.held_kind {
                if held >= self.character_kinds.len() {
                    return Err(GpuError::CharacterKindReference {
                        character: character_index,
                        kind: held,
                        kinds: self.character_kinds.len(),
                    });
                }
            }
            if character.clip_pool.is_empty() {
                return Err(GpuError::EmptyClipPool {
                    character: character_index,
                });
            }
        }
        for draw in self.draws.iter() {
            if !draw.indices.len().is_multiple_of(3) {
                return Err(GpuError::InvalidIndexCount {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.indices.len() > u32::MAX as usize {
                return Err(GpuError::IndexCountTooLarge {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.texture >= self.textures.len() {
                return Err(GpuError::TextureReference {
                    draw: draw.name.clone(),
                    texture: draw.texture,
                    textures: self.textures.len(),
                });
            }
            if !draw.model.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteTransform {
                    piece: draw.name.clone(),
                });
            }
            if !draw.uv_scale.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteUvScale {
                    piece: draw.name.clone(),
                });
            }
            for (vertex, value) in draw.vertices.iter().enumerate() {
                if !value
                    .position
                    .iter()
                    .chain(value.uv.iter())
                    .chain(value.lm_uv.iter())
                    .chain(value.normal.iter())
                    .all(|value| value.is_finite())
                {
                    return Err(GpuError::NonFiniteVertex {
                        piece: draw.name.clone(),
                        vertex,
                    });
                }
            }
            if let Some(index) = draw
                .indices
                .iter()
                .copied()
                .find(|index| *index as usize >= draw.vertices.len())
            {
                return Err(GpuError::IndexOutOfRange {
                    piece: draw.name.clone(),
                    index,
                    vertices: draw.vertices.len(),
                });
            }
            if draw.stages.is_empty() {
                return Err(GpuError::NoTextureStage {
                    piece: draw.name.clone(),
                });
            }
            for stage in &draw.stages {
                if let StageSource::Texture(index) = stage.source {
                    if index >= self.textures.len() {
                        return Err(GpuError::TextureReference {
                            draw: draw.name.clone(),
                            texture: index,
                            textures: self.textures.len(),
                        });
                    }
                }
                if !stage.uv_scale.iter().all(|value| value.is_finite()) {
                    return Err(GpuError::NonFiniteUvScale {
                        piece: draw.name.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

pub(super) fn validate_texture(key: &str, texture: &DecodedTexture) -> Result<(), GpuError> {
    validate_rgba_dims(key, texture.width, texture.height, texture.rgba.len())?;
    // Item 2: a shipped DDS mip chain's extra levels get the same dimension/byte-length
    // check as level 0 -- `Assets::texture_rgba` already validates these at decode time, but
    // `DecodedTexture` is a public type any caller can construct directly, so this is re-checked
    // here too (the same defense-in-depth this function already gave level 0).
    for (index, mip) in texture.shipped_mips.iter().enumerate() {
        let mip_key = format!("{key} (shipped mip {})", index + 1);
        validate_rgba_dims(&mip_key, mip.width, mip.height, mip.rgba.len())?;
        // Review finding: the check above only ever compared a mip against ITS OWN claimed
        // dimensions, never against level 0's -- a hand-built `DecodedTexture` (public fields, any
        // caller can construct one directly) carrying a mip that does not fit the standard
        // "halve, floor at 1" pyramid would pass this function and then panic inside
        // `wgpu::Queue::write_texture`, which expects exactly this shape. `shipped_mips[index]` is
        // mip level `index + 1` (level 0 is `texture.width`/`texture.height` themselves).
        let shift = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let expected_width = texture.width.checked_shr(shift).unwrap_or(0).max(1);
        let expected_height = texture.height.checked_shr(shift).unwrap_or(0).max(1);
        if mip.width != expected_width || mip.height != expected_height {
            return Err(GpuError::InvalidMipChain {
                key: key.to_owned(),
                level: index + 1,
                width: mip.width,
                height: mip.height,
                expected_width,
                expected_height,
            });
        }
    }
    Ok(())
}

pub(super) fn validate_rgba_dims(
    key: &str,
    width: u32,
    height: u32,
    rgba_len: usize,
) -> Result<(), GpuError> {
    let expected = usize::try_from(u64::from(width) * u64::from(height))
        .ok()
        .and_then(|pixels| pixels.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba_len) {
        return Err(GpuError::InvalidTexture {
            key: key.to_owned(),
            width,
            height,
            rgba_len,
        });
    }
    Ok(())
}

/// Performs every device-limit and checked-size check before GPU resource creation/upload.
/// It is public so tests and future callers can reject invalid data without a GPU device.
pub fn validate_gpu_requirements(
    prepared: &PreparedLevel,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    prepared.validate()?;
    validate_target_limits(width, height, limits)?;
    require_minimum("bind groups", u64::from(limits.max_bind_groups), 3)?;
    require_minimum(
        "bindings per bind group",
        u64::from(limits.max_bindings_per_bind_group),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "non-sampler bindings",
        u64::from(limits.max_non_sampler_bindings),
        3,
    )?;
    let maps = if prepared.lightmap.is_some() { 2 } else { 1 };
    require_minimum(
        "sampled textures per shader stage",
        u64::from(limits.max_sampled_textures_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "samplers per shader stage",
        u64::from(limits.max_samplers_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "uniform buffers per shader stage",
        u64::from(limits.max_uniform_buffers_per_shader_stage),
        2,
    )?;
    require_minimum("vertex buffers", u64::from(limits.max_vertex_buffers), 1)?;
    require_minimum(
        "vertex attributes",
        u64::from(limits.max_vertex_attributes),
        4,
    )?;
    require_minimum(
        "vertex buffer array stride",
        u64::from(limits.max_vertex_buffer_array_stride),
        size_of::<GpuVertex>() as u64,
    )?;
    require_minimum(
        "inter-stage shader components",
        u64::from(limits.max_inter_stage_shader_components),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "color attachments",
        u64::from(limits.max_color_attachments),
        1,
    )?;
    require_minimum(
        "color attachment bytes per sample",
        u64::from(limits.max_color_attachment_bytes_per_sample),
        4,
    )?;
    validate_uniform_buffer_limit("camera uniform", size_of::<CameraUniform>() as u64, limits)?;
    validate_uniform_buffer_limit("draw uniform", size_of::<DrawUniform>() as u64, limits)?;
    for (key, texture) in prepared.texture_keys.iter().zip(prepared.textures.iter()) {
        validate_texture_for_limits(key, texture, limits)?;
    }
    for draw in prepared.draws.iter() {
        validate_draw_for_limits(draw, limits)?;
    }
    Ok(())
}

pub(super) fn validate_target_limits(
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    if width == 0 || height == 0 {
        return Err(GpuError::ZeroTargetSize);
    }
    require_limit(
        "target/depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "target/depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )
}

pub(super) fn require_limit(
    resource: &'static str,
    value: u64,
    limit: u64,
) -> Result<(), GpuError> {
    if value > limit {
        Err(GpuError::LimitExceeded {
            resource,
            value,
            limit,
        })
    } else {
        Ok(())
    }
}

pub(super) fn require_minimum(
    resource: &'static str,
    available: u64,
    required: u64,
) -> Result<(), GpuError> {
    if available < required {
        Err(GpuError::LimitExceeded {
            resource,
            value: required,
            limit: available,
        })
    } else {
        Ok(())
    }
}

pub(super) fn checked_bytes(
    resource: &'static str,
    count: usize,
    stride: usize,
) -> Result<u64, GpuError> {
    let count = u64::try_from(count).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    let stride = u64::try_from(stride).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    count
        .checked_mul(stride)
        .ok_or(GpuError::ArithmeticOverflow { resource })
}

/// Checked RGBA8 upload stride, exposed for allocation-free validation of hostile dimensions.
pub fn rgba8_bytes_per_row(width: u32) -> Result<u32, GpuError> {
    width.checked_mul(4).ok_or(GpuError::ArithmeticOverflow {
        resource: "RGBA bytes per row",
    })
}

/// Exact allocation size of wgpu 22's `create_buffer_init`: zero remains zero; nonzero contents
/// are rounded up to `COPY_BUFFER_ALIGNMENT` and therefore allocate at least four bytes.
pub fn buffer_init_allocation_size(raw_bytes: u64) -> Result<u64, GpuError> {
    if raw_bytes == 0 {
        return Ok(0);
    }
    let alignment = wgpu::COPY_BUFFER_ALIGNMENT;
    let mask = alignment - 1;
    let aligned = raw_bytes
        .checked_add(mask)
        .ok_or(GpuError::ArithmeticOverflow {
            resource: "buffer initialization allocation",
        })?
        & !mask;
    Ok(aligned.max(alignment))
}

pub(super) fn validate_buffer_init_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)
}

pub(super) fn validate_uniform_buffer_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)?;
    require_limit(
        resource,
        allocated,
        u64::from(limits.max_uniform_buffer_binding_size),
    )
}

pub(super) fn validate_texture_for_limits(
    key: &str,
    texture: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    validate_texture(key, texture)?;
    require_limit(
        "texture width",
        u64::from(texture.width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "texture height",
        u64::from(texture.height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let _ = rgba8_bytes_per_row(texture.width)?;
    Ok(())
}

pub(super) fn validate_draw_for_limits(
    draw: &PreparedDraw,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let vertex_bytes = checked_bytes("vertex buffer", draw.vertices.len(), size_of::<GpuVertex>())?;
    let index_bytes = checked_bytes("index buffer", draw.indices.len(), size_of::<u32>())?;
    validate_buffer_init_limit("vertex buffer", vertex_bytes, limits)?;
    validate_buffer_init_limit("index buffer", index_bytes, limits)?;
    Ok(())
}
