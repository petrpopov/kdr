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
    /// Размеры записи [`DecodedTexture::shipped_mips`] не образуют стандартную mip-пирамиду «половина, пол в 1», которой требует её место в цепочке. `validate_texture` раньше сверял только длину байт каждого mip с ЕГО ЖЕ заявленными размерами, но не согласованность этих размеров с уровнем 0, — так что собранная вручную [`DecodedTexture`] (публичный тип с публичными полями), несущая, например, mip 3×3 под базой 4×4, паниковала бы внутри `wgpu::Queue::write_texture`, а не отвергалась здесь.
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
    /// [`PlacedParticles`] называет материал, которого нет в [`PreparedLevel::particle_materials`].
    ParticleMaterialReference {
        system: String,
        material: usize,
        materials: usize,
    },
    /// Список стадий [`PreparedDraw`] разрешился в ноль рисуемых стадий — нужна хотя бы одна, поскольку draw без них нечего делать [`GpuLevel::render`].
    NoTextureStage {
        piece: String,
    },
    /// Список материалов [`CharacterKind`] не параллелен списку кусков его сетки: каждый вызывающий (`crate::level::scene::load_population`) строит один материал на запись `mesh.pieces()`, так что расхождение здесь значит, что [`PreparedLevel::merge`]/struct-update собрал вид против сетки, которой он не принадлежит.
    CharacterKindMaterialCount {
        kind: usize,
        pieces: usize,
        materials: usize,
    },
    /// Материал [`CharacterKind`] называет индекс текстуры, за которым ничего нет в [`PreparedLevel::textures`].
    CharacterTextureReference {
        kind: usize,
        texture: usize,
        textures: usize,
    },
    /// [`PlacedCharacterInstance`] называет индекс [`CharacterKind`], за которым ничего нет в [`PreparedLevel::character_kinds`].
    CharacterKindReference {
        character: usize,
        kind: usize,
        kinds: usize,
    },
    /// [`PlacedCharacterInstance`] несёт пустой пул клипов — `crate::level::skin_pass::SkinPass` было бы вообще не из чего выбирать клип.
    EmptyClipPool {
        character: usize,
    },
    ResourceMismatch,
    /// Ключ кэша draw'а не имеет записи в [`GpuLevel::pipelines`] на момент рендера. Инвариант, который это охраняет («конвейер построен для ключа каждого draw при создании/смене формата»), сегодня держится на всех путях модуля; это защитная ошибка, а не паника, потому что крейт не паникует на путях данных.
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
