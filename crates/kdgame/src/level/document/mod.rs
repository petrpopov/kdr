//! Exact reader for the outer recursive `.mllev` archive.
//!
//! `root/general/shared/mesh/<n>` holds reusable asset repositories.  Rendered static geometry
//! instead comes from the declared `root/transient/floors/*/basis/mesh` payloads; neither class
//! of repository is discovered by scanning the enclosing level file for a magic tag.

use super::basis::BasisGeometry;
use super::lightmap::LightmapAtlas;
use mll_core::io::IbinStream;
use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::ops::Range;
use storage::registry::Registry;
use storage::{Repository, StorageError};
use vis::algebra::Matrix3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};

mod budget;
mod error;
mod helpers;
mod parser;
mod placements;

use self::budget::*;
pub use self::error::*;
use self::helpers::*;
use self::parser::*;
pub use self::placements::*;

/// (сток ВЗ): обе версии внешнего архива, которые несёт стоковая поставка.
/// 1.0 — пять карт КДР-эры (`c_road44`, `pd_5floor*`); 1.1 — двенадцать карт ВЗ:ПИ
/// (`academy`, `metro`, …). Разбор probe'а `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`:
/// фрейминг (имя-CStr, kind, payload, count — рекурсивно) у обеих версий ИДЕНТИЧЕН
/// (оба представителя проходятся ровно до EOF), внутренний формат `general/basis`
/// тоже; единственное ФОРМАТНОЕ различие — 1.1 не пишет `root/transient` вовсе.
const ARCHIVE_VERSIONS: [(u32, u32); 2] = [(1, 0), (1, 1)];

const MAX_DEPTH: usize = 256;

/// Corpus maximum is 788 archive nodes/map; 8192 leaves more than tenfold headroom.
const MAX_ENTRIES: usize = 8_192;

/// Names in shipped maps are short; 4 KiB allows modded names without unbounded allocations.
const MAX_NAME_BYTES: usize = 4 * 1024;

/// Sum of display paths across all SectionRecords; 8 MiB is far above the shipped corpus.
const MAX_TOTAL_PATH_BYTES: usize = 8 * 1024 * 1024;

const MIN_ENTRY_BYTES: usize = 13; // empty name + kind + payload_size + child_count
const MAX_OBJECT_PROPERTIES: usize = 4 * 1024;

/// The archive leaf holding the level's primary render geometry (load step 7, `sub_418890`).
const BASIS_PATH: &str = "root/general/basis/dat";

/// The archive leaf holding the baked lightmap atlas (load step 14, `sub_41E040`).
const LIGHTMAP_PATH: &str = "root/general/lightmap/dat";

/// The smallest trailing record that can hold the static prefix: `u32` mesh index, a 4x4 matrix,
/// and the 44 bytes that follow it in the narrowest shipped form. See [`ObjectPlacement`] for the
/// corpus measurement behind treating this as a MINIMUM rather than an exact size.
const STATIC_OBJECT_MIN_REMAINDER_BYTES: usize = 112;

/// A parsed named entry, including generic/deferred sections that M2 intentionally does not activate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRecord {
    /// Lossy display path, rooted at `root`; use `name_bytes` for exact identity.
    pub path: String,
    /// Exact raw C-string bytes for this entry name (without its NUL terminator).
    pub name_bytes: Vec<u8>,
    /// The outer archive version inherited by the entry.
    pub version: (u32, u32),
    /// Declared direct-child count.
    pub count: u32,
    /// Full entry byte range, including its recursively framed children.
    pub range: Range<usize>,
}

/// A fully framed `.mllev` document.
#[derive(Debug)]
pub struct LevelDocument {
    /// Reusable mesh repositories from `root/general/shared/mesh/<n>`.  M2 retains these for
    /// future object instancing but deliberately does not render them as level geometry.
    pub shared_meshes: Vec<Mesh>,
    /// Static world geometry from `root/transient/floors/*/basis/mesh`, in archive floor order.
    pub static_meshes: Vec<Mesh>,
    /// Safe static object instances from `root/general/floors/*/object/*`.
    pub object_placements: Vec<ObjectPlacement>,
    /// Effect instances from `root/general/floors/*/effect/*`, in archive order.
    pub effect_placements: Vec<EffectPlacement>,
    /// One entry per `general/floors/*/effect/*` record this port could not read, holding its
    /// trailing byte count. Reported in the load summary for the same reason
    /// [`Self::deferred_object_placements`] is: an effect that silently vanishes is light the
    /// original draws and this port does not.
    pub deferred_effect_placements: Vec<usize>,
    /// Источники звука `root/general/floors/*/sound/*`, в порядке архива — вектор уровня `+0x8E0`.
    pub sound_placements: Vec<SoundPlacement>,
    /// По записи на каждый узел `sound`, который порт прочитать не смог, с числом хвостовых байт.
    /// Считаются, а не выбрасываются молча, по той же причине, что и
    /// [`Self::deferred_effect_placements`]: пропавший источник — это тишина там, где у оригинала
    /// звук.
    pub deferred_sound_placements: Vec<usize>,
    /// The trailing-record size of every `general/floors/*/object/*` entry too short to hold the
    /// static prefix, one entry per skipped placement. Empty on all 32 shipped maps.
    ///
    /// Kept because a skipped placement is geometry the original draws and this port does not, and
    /// that gap used to be invisible: the count is reported in the level load summary rather than
    /// discarded, so a modded or future map that trips it says so instead of quietly rendering
    /// less. See [`ObjectPlacement`] for what the old exact-size rule cost.
    pub deferred_object_placements: Vec<usize>,
    /// The level's primary render geometry from `root/general/basis/dat` — the only stream that
    /// carries a second (lightmap) UV set.  `None` when the map declares no such leaf.
    pub basis: Option<BasisGeometry>,
    /// The level's baked lightmap atlas from `root/general/lightmap/dat`, expanded to RGBA.
    /// `None` when the map declares no such leaf, in which case it renders base-texture only.
    pub lightmap: Option<LightmapAtlas>,
    pub sections: Vec<SectionRecord>,
    pub consumed: usize,
}

impl LevelDocument {
    /// Parse one complete `.mllev` byte buffer, including inactive deferred archive sections.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, LevelError> {
        Parser::new(level, bytes).parse()
    }
}
