//! Ошибка GPU-уровня `GpuError` и её текст.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    InvalidIndexCount {
        piece: String,
        count: usize,
    },
    IndexOutOfRange {
        piece: String,
        index: u32,
        vertices: usize,
    },
    IndexCountTooLarge {
        piece: String,
        count: usize,
    },
    NonFiniteVertex {
        piece: String,
        vertex: usize,
    },
    NonFiniteTransform {
        piece: String,
    },
    NonFiniteUvScale {
        piece: String,
    },
    NonFiniteBounds,
    InvalidTexture {
        key: String,
        width: u32,
        height: u32,
        rgba_len: usize,
    },
    /// A [`DecodedTexture::shipped_mips`] entry's dimensions do not form the standard "halve, floor
    /// at 1" mip pyramid its position in the chain requires (review finding: `validate_texture`
    /// previously only checked each mip's byte length against ITS OWN claimed dimensions, never
    /// that those dimensions were consistent with level 0's -- so a hand-built [`DecodedTexture`]
    /// (a public type with public fields) carrying e.g. a 3x3 mip under a 4x4 base would panic
    /// inside `wgpu::Queue::write_texture` instead of being rejected here).
    InvalidMipChain {
        key: String,
        level: usize,
        width: u32,
        height: u32,
        expected_width: u32,
        expected_height: u32,
    },
    TextureReference {
        draw: String,
        texture: usize,
        textures: usize,
    },
    /// A [`PlacedParticles`] names a material with no entry in
    /// [`PreparedLevel::particle_materials`].
    ParticleMaterialReference {
        system: String,
        material: usize,
        materials: usize,
    },
    /// A [`PreparedDraw`]'s stage list resolved to zero renderable stages -- design doc §2 requires
    /// at least one, since a draw with none has nothing for [`GpuLevel::render`] to do.
    NoTextureStage {
        piece: String,
    },
    /// A [`CharacterKind`]'s material list is not parallel to its mesh's piece list -- every
    /// caller (`crate::level::scene::load_population`) builds one material per `mesh.pieces()`
    /// entry, so a mismatch here means a [`PreparedLevel::merge`]/struct-update assembled a
    /// kind against a mesh it does not belong to.
    CharacterKindMaterialCount {
        kind: usize,
        pieces: usize,
        materials: usize,
    },
    /// A [`CharacterKind`]'s material names a texture index with nothing behind it in
    /// [`PreparedLevel::textures`].
    CharacterTextureReference {
        kind: usize,
        texture: usize,
        textures: usize,
    },
    /// A [`PlacedCharacterInstance`] names a [`CharacterKind`] index with nothing behind it in
    /// [`PreparedLevel::character_kinds`].
    CharacterKindReference {
        character: usize,
        kind: usize,
        kinds: usize,
    },
    /// A [`PlacedCharacterInstance`] carries an empty clip pool -- there would be nothing for
    /// `crate::level::skin_pass::SkinPass` to pick a clip from at all.
    EmptyClipPool {
        character: usize,
    },
    ResourceMismatch,
    /// A draw's cache key has no entry in [`GpuLevel::pipelines`] at render time. The invariant
    /// this guards ("a pipeline was built for every draw's key at create/format-change time") holds
    /// for every path in this module today; this is a defensive error rather than a panic because
    /// the crate is data-path panic-free.
    MissingPipeline {
        draw: String,
    },
    ZeroTargetSize,
    ArithmeticOverflow {
        resource: &'static str,
    },
    LimitExceeded {
        resource: &'static str,
        value: u64,
        limit: u64,
    },
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIndexCount { piece, count } => {
                write!(f, "piece {piece:?} has non-triangle index count {count}")
            }
            Self::IndexOutOfRange {
                piece,
                index,
                vertices,
            } => write!(
                f,
                "piece {piece:?} index {index} exceeds {vertices} vertices"
            ),
            Self::IndexCountTooLarge { piece, count } => write!(
                f,
                "piece {piece:?} has {count} indices, exceeding GPU range"
            ),
            Self::NonFiniteVertex { piece, vertex } => {
                write!(f, "piece {piece:?} vertex {vertex} is non-finite")
            }
            Self::NonFiniteTransform { piece } => {
                write!(f, "piece {piece:?} has a non-finite transform")
            }
            Self::NonFiniteUvScale { piece } => {
                write!(f, "piece {piece:?} has a non-finite UV scale")
            }
            Self::NonFiniteBounds => write!(f, "level bounds contain a non-finite component"),
            Self::InvalidTexture {
                key,
                width,
                height,
                rgba_len,
            } => write!(
                f,
                "texture {key:?} has invalid RGBA8 dimensions {width}x{height} ({rgba_len} bytes)"
            ),
            Self::InvalidMipChain {
                key,
                level,
                width,
                height,
                expected_width,
                expected_height,
            } => write!(
                f,
                "texture {key:?} shipped mip {level} is {width}x{height}, expected \
                 {expected_width}x{expected_height} for a standard mip pyramid"
            ),
            Self::TextureReference {
                draw,
                texture,
                textures,
            } => write!(
                f,
                "draw {draw:?} references texture {texture}, only {textures} available"
            ),
            Self::ParticleMaterialReference {
                system,
                material,
                materials,
            } => write!(
                f,
                "particle system {system:?} references material {material}, only {materials} available"
            ),
            Self::NoTextureStage { piece } => {
                write!(f, "piece {piece:?} resolved no renderable stage")
            }
            Self::CharacterKindMaterialCount {
                kind,
                pieces,
                materials,
            } => write!(
                f,
                "character kind {kind} has {pieces} mesh pieces but {materials} materials"
            ),
            Self::CharacterTextureReference {
                kind,
                texture,
                textures,
            } => write!(
                f,
                "character kind {kind} references texture {texture}, only {textures} available"
            ),
            Self::CharacterKindReference {
                character,
                kind,
                kinds,
            } => write!(
                f,
                "character {character} references kind {kind}, only {kinds} available"
            ),
            Self::EmptyClipPool { character } => {
                write!(f, "character {character} has an empty clip pool")
            }
            Self::ResourceMismatch => write!(
                f,
                "prepared level differs from the GPU resources created for it"
            ),
            Self::MissingPipeline { draw } => write!(
                f,
                "draw {draw:?} has no cached pipeline for its render-state key"
            ),
            Self::ZeroTargetSize => write!(f, "cannot render into a zero-sized target"),
            Self::ArithmeticOverflow { resource } => {
                write!(f, "{resource} size arithmetic overflow")
            }
            Self::LimitExceeded {
                resource,
                value,
                limit,
            } => write!(f, "{resource} value {value} exceeds device limit {limit}"),
        }
    }
}
