#![forbid(unsafe_code)]
//! `vis` — the engine's serializable `[Vis.*]` scene / geometry OBJECT MODEL (port of `vis.dll`).
//!
//! `vis` is "Storage, part 2": `crates/storage/` frames a `Repository` and keeps each object body
//! opaque; `vis` defines the ~13 concrete `Storage::PersistentBase` subclasses whose `store` /
//! `from_slot(ReadSlot)` produce & consume those blobs. It is **NOT** a graphics renderer — the
//! rasterization/ray-tracing lives in `vis_mesh`/`kdgame`.
//!
//! See `recon/RECON.md` (§3 Storage integration, §4 Channel model, §5 field schemas).

pub mod algebra;
pub mod animtrack;
pub mod channel;
pub mod material;
pub mod node;
pub mod optionset;
pub mod particles;
pub mod piece;
pub mod polygroup;
pub mod registry;
pub mod shape;

pub use registry::register_all;

/// Check a typed-body element count before allocating its vector.
pub(crate) fn checked_elements(
    slot: &storage::slot::ReadSlot,
    count: u32,
    min_element_bytes: usize,
    detail: &'static str,
) -> storage::Result<usize> {
    let count = count as usize;
    if count > slot.remaining() / min_element_bytes {
        return Err(storage::StorageError::Malformed(detail));
    }
    Ok(count)
}
