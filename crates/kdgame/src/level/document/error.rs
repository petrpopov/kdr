//! Ошибка чтения документа уровня `LevelError` и её виды.

use super::*;

/// Причина, по которой документ уровня не удалось прочитать точно.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelErrorKind {
    UnsupportedVersion {
        major: u32,
        minor: u32,
    },
    BadName {
        expected: String,
        got: String,
    },
    BadPath {
        expected: String,
    },
    BadCount {
        expected: u32,
        got: u32,
    },
    BadKind {
        expected: u32,
        got: u32,
    },
    Truncated {
        needed: usize,
        remaining: usize,
    },
    StorageRestore(StorageError),
    StorageBlockMismatch {
        declared: usize,
        consumed: usize,
    },
    TrailingBytes {
        remaining: usize,
    },
    NestingTooDeep,
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
    Allocation {
        resource: &'static str,
    },
    NonFiniteObjectTransform,
    ObjectMeshIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// Грань `general/basis` ссылается на вершину за концом таблицы вершин. `sub_418890` бросает `_STL::__stl_throw_out_of_range("vector")` ровно при этом условии.
    BasisIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// Грань `general/basis` называет материал вне таблицы имён секции.
    BasisMaterialOutOfBounds {
        index: u32,
        available: usize,
    },
    NonFiniteBasisVertex,
    /// Атлас `general/lightmap` с битностью, которую этот читатель не поддерживает. Каждая поставочная карта — 24bpp RGB.
    UnsupportedLightmapDepth {
        bpp: u32,
    },
}

/// Контекстная ошибка читателя `.mllev`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelError {
    pub level: String,
    pub section: String,
    pub offset: usize,
    pub kind: LevelErrorKind,
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "level {:?}, section {:?}, offset 0x{:X}: ",
            self.level, self.section, self.offset
        )?;
        match &self.kind {
            LevelErrorKind::UnsupportedVersion { major, minor } => {
                write!(f, "unsupported archive version {major}.{minor}")
            }
            LevelErrorKind::BadName { expected, got } => {
                write!(f, "expected entry {expected:?}, got {got:?}")
            }
            LevelErrorKind::BadPath { expected } => write!(f, "missing required path {expected:?}"),
            LevelErrorKind::BadCount { expected, got } => {
                write!(f, "expected count {expected}, got {got}")
            }
            LevelErrorKind::BadKind { expected, got } => {
                write!(f, "expected kind {expected}, got {got}")
            }
            LevelErrorKind::Truncated { needed, remaining } => {
                write!(f, "truncated input: need {needed} bytes, have {remaining}")
            }
            LevelErrorKind::StorageRestore(error) => {
                write!(f, "Storage repository restore failed: {error}")
            }
            LevelErrorKind::StorageBlockMismatch { declared, consumed } => write!(
                f,
                "Storage repository consumed {consumed} of declared {declared} bytes"
            ),
            LevelErrorKind::TrailingBytes { remaining } => write!(f, "{remaining} trailing bytes"),
            LevelErrorKind::NestingTooDeep => write!(f, "archive nesting exceeds {MAX_DEPTH}"),
            LevelErrorKind::ResourceLimit { resource, limit } => {
                write!(f, "{resource} exceeds document limit {limit}")
            }
            LevelErrorKind::Allocation { resource } => {
                write!(f, "allocation failed for {resource}")
            }
            LevelErrorKind::NonFiniteObjectTransform => {
                write!(f, "static object placement matrix has a non-finite value")
            }
            LevelErrorKind::ObjectMeshIndexOutOfBounds { index, available } => write!(
                f,
                "static object shared mesh index {index} is outside {available} repositories"
            ),
            LevelErrorKind::BasisIndexOutOfBounds { index, available } => write!(
                f,
                "basis face vertex index {index} is outside {available} vertices"
            ),
            LevelErrorKind::BasisMaterialOutOfBounds { index, available } => write!(
                f,
                "basis face material index {index} is outside {available} names"
            ),
            LevelErrorKind::NonFiniteBasisVertex => {
                write!(f, "basis vertex has a non-finite value")
            }
            LevelErrorKind::UnsupportedLightmapDepth { bpp } => {
                write!(f, "lightmap atlas bit depth {bpp} is not supported")
            }
        }
    }
}

impl Error for LevelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            LevelErrorKind::StorageRestore(error) => Some(error),
            _ => None,
        }
    }
}
