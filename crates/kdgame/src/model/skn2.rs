//! `.SKIN` (`SKN2`) reader — kdgame's own binary skin format.
//!
//! This is `kdgame.exe`'s format, not `vis_mesh.dll`'s: the engine loads meshes as `MASCEV04`
//! `Storage::Repository`s (`/meshes/<name>.masce`, not shipped at all), while `.SKIN` is what the
//! game itself parses before handing geometry to the engine. Full derivation, byte-for-byte
//! validation and the decompiled call tree (`sub_43BFEA` → `sub_455D00` → `sub_4B2140`/
//! `sub_4B1E80`/`sub_455950`) live in `crates/vis_mesh/recon/SKN2-FORMAT.md`; this module is a
//! direct transcription of the pinned layout, not a fresh reconstruction.
//!
//! # What the file is NOT
//!
//! A `.SKIN` carries **no bone transforms and no parent hierarchy** — only the distinct bone names
//! referenced by its per-vertex bind records (`SKN2-FORMAT.md`'s "Bone / node set"). The actual
//! skeleton (transforms + hierarchy) lives in a companion `.SKEL` file, read by a sibling module
//! (`crates/kdgame/src/model/skel.rs`). Don't invent transforms here.
//!
//! # Magic dispatch
//!
//! `sub_43BF40` distinguishes three formats by the first five bytes ([ДИЗ 0x43BF40, copy
//! `/tmp/kdgame_kdr102.exe`): the pinned `SKN2\0` layout, the older binary `SKIN\0` layout
//! (`strcmp(buf, "SKIN")` — same header and the same per-piece reader `sub_4B2140`, a different
//! skinning section, read by `sub_456190`/`sub_456070` and transcoded into the SKN2 runtime
//! shape by `sub_454B60`), and a plain-text `"Skin "` format with its own third loader
//! (`sub_458FB0`/`sub_459C30`) this reader does not implement. The format document, scoped to
//! the 203 shipped files under `datavz/**/Skins/`, found exactly one shipped file using a legacy
//! magic (`Vehicles/chmo.SKIN`, literal bytes `"Skin "`). Sweeping the **full** 614-file `.SKIN`
//! corpus turns up 72 files stamped `"SKIN\0"` (no trailing space) under `kdr_animations/**` —
//! eight of them are the `item_model` skins of droppable items (money, case, moneycase,
//! notebook, old_key, old_weapon, sapper_armor, reactor_small) plus the `What_is` fallback, so
//! KDR-102 taught this reader the legacy binary layout: the pieces parse with the same code and
//! the record-based skinning section is transcoded into the same [`Skinning`] shape ([ДАН]
//! byte-follower validated the layout against all 72 shipped files to exact EOF, and pinned the
//! entry semantics — `(piece, vertex)` target, per-vertex weights summing to 1.0 — against the
//! whole corpus). The text `"Skin "` magic stays [`SkinErrorKind::UnrecognizedMagic`].
//!
//! # Format layout (little-endian, from `SKN2-FORMAT.md`)
//!
//! ```text
//! magic "SKN2\0" (5B) | payloadSize:u32 | version:u32 (must be 0x8001) | pieceCount:u32
//! pieceCount × {
//!     nameLen:u32, name (nameLen B, no NUL)
//!     vertexCount:u32, vertexCount × { position:f32[3] normal:f32[3] uv:f32[2] }  (32B/vertex)
//!     indexCount:u32 (a multiple of 3), indexCount × u16 (every index < vertexCount)
//! }
//! bucketCounts:u32[5]   (# verts with 1..5 bone influences; Σ == bindCount)
//! blockB:u32[5]         (aux offset/stride table, not needed to parse — kept verbatim)
//! aux:u32                (sub_455950 v50, not needed to parse — kept verbatim)
//! for k in 0..5: bucketCounts[k] × (5*(k+1) raw f32)   ("5 floats per bone influence")
//! bindCount:u32          (== total vertex count across every piece)
//! bindCount × { boneSlot: STRING[5] (empty = unused), pad0:u32, pad1:u32 }
//! -- EOF: cursor must equal the byte length exactly --
//! ```
//!
//! Strings throughout are `u32` length + raw bytes, with **no NUL terminator** — unlike the
//! archive readers elsewhere in this crate (`level/document.rs`), which read NUL-terminated
//! C-strings. Don't cross the conventions.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// `sub_43BFEA`'s pinned tag: 4 letters + an explicit NUL (`fwrites 5 bytes`), not a NUL-terminated
/// C-string read.
const SKN2_MAGIC: [u8; 5] = *b"SKN2\0";
/// The legacy binary tag: `sub_43BF40`'s second `strcmp` compares the same 5-byte read against
/// `"SKIN"` (the NUL byte making it a C string). Same header and per-piece layout as `SKN2`, a
/// different skinning section — see [`Skin::parse`].
const LEGACY_MAGIC: [u8; 5] = *b"SKIN\0";
/// The only version `sub_455D00` reads geometry for; every one of the 540 shipped `SKN2`-tagged
/// files (across both `.SKIN` trees) carries exactly this value.
const VERSION: u32 = 0x8001;
/// Bytes per on-disk vertex: `position:f32[3]` + `normal:f32[3]` + `uv:f32[2]`.
const VERTEX_BYTES: usize = 32;
/// Influence-count buckets: vertices skinned to 1..5 bones.
const INFLUENCE_BUCKETS: usize = 5;
/// Bone name slots per per-vertex bind record.
const BONE_SLOTS: usize = 5;
/// One legacy skinning entry: 7 dwords — exporter-garbage `u32`, `offset:f32[3]`, `weight:f32`,
/// then the `(piece, vertex)` target ([ДАН] measured on the whole shipped legacy corpus).
const LEGACY_ENTRY_BYTES: usize = 28;
/// Where the entry's target piece sits inside one 28-byte entry.
const LEGACY_ENTRY_PIECE_OFFSET: usize = 20;
/// Where the entry's target vertex sits inside one 28-byte entry.
const LEGACY_ENTRY_VERTEX_OFFSET: usize = 24;

/// Corpus maximum is 18 pieces (`bik14.SKIN` alone has 1); wide headroom for modded content without
/// letting a corrupt count drive an unbounded reservation before anything is validated.
const MAX_PIECES: usize = 4_096;
/// Corpus maximum is 14 779 vertices in one piece.
const MAX_VERTICES_PER_PIECE: usize = 1_000_000;
/// Corpus maximum is 55 575 indices in one piece (a multiple of 3, checked separately).
const MAX_INDICES_PER_PIECE: usize = 3_000_000;
/// Corpus maximum name (piece material name or bone slot name) is 31 bytes.
const MAX_NAME_BYTES: usize = 4 * 1024;
/// `bindCount` equals the total vertex count across every piece; corpus maximum is 15 761.
const MAX_BIND_COUNT: usize = 1_000_000;

/// One on-disk vertex: renderer-neutral position/normal/uv, exactly as stored.
///
/// The engine renormalizes `normal` at load time (`fsqrt`); this reader stores it raw, matching
/// [`crate::model`]'s convention of keeping readers a faithful transcription rather than a partial
/// engine reimplementation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// One piece: `sub_4B1E80`'s per-piece geometry. The piece's `name` doubles as its material name —
/// `SKN2` carries no separate material list (see the module doc's "what the file does not contain").
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPiece {
    pub name: String,
    /// Empty on some shipped pieces (`Vehicles/drone.SKIN`) — valid data, not an error; see the
    /// module doc.
    pub vertices: Vec<SkinVertex>,
    /// Triangle list; `len() % 3 == 0` and every index is `< vertices.len()`, both enforced while
    /// reading.
    pub indices: Vec<u16>,
}

/// One `bucketCounts[k]` vertex's raw skin-weight entry: `5 * (k + 1)` floats, 5 per bone influence.
///
/// `SKN2-FORMAT.md` documents the block's existence and per-entry width but not what the 5 floats
/// *within* one influence individually mean ("not needed to parse" only covers `blockB`/`aux`, but
/// nothing pins the weight floats' sub-structure either) — so they are kept as an undifferentiated
/// group rather than guessed apart into named fields.
pub type SkinWeightEntry = Vec<f32>;

/// One `bindCount` per-vertex bind record: which bones (by name) a vertex is skinned to.
///
/// **Carries no weight itself** — the weight lives in the separate bucket the vertex's influence
/// count places it in (`Skinning::weight_blocks`); this record is purely the name lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoneBind {
    /// Up to 5 bone name slots; an empty string marks an unused slot (fewer than 5 influences).
    pub bone_slots: [String; BONE_SLOTS],
    pub pad0: u32,
    pub pad1: u32,
}

/// The skinning section (`sub_455950`), once per file, after every piece.
#[derive(Debug, Clone, PartialEq)]
pub struct Skinning {
    /// `bucket_counts[k]` = number of vertices skinned to `k + 1` bones. `Σ == bind_count`.
    pub bucket_counts: [u32; INFLUENCE_BUCKETS],
    /// Auxiliary offset/stride table `sub_455950` rebuilds at runtime; kept verbatim, uninterpreted
    /// (per the format document, "not needed to parse").
    pub block_b: [u32; INFLUENCE_BUCKETS],
    /// `sub_455950`'s local `v50`; kept verbatim, uninterpreted.
    pub aux: u32,
    /// `weight_blocks[k]` holds `bucket_counts[k]` entries, one per vertex in that influence bucket.
    pub weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS],
    /// One record per vertex across the whole file (`bind_count` of them, `Σ bucket_counts` too).
    pub binds: Vec<BoneBind>,
}

/// A fully parsed `.SKIN` file.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    /// `fileSize - 9`, read from the file and checked against the real remaining length.
    pub payload_size: u32,
    pub version: u32,
    pub pieces: Vec<SkinPiece>,
    pub skinning: Skinning,
}

impl Skin {
    /// Parses one complete `.SKIN` byte buffer. `name` is a caller-supplied label (a path or file
    /// stem) carried into every error for context, matching [`crate::logic::grid::Grid::parse`]'s
    /// convention.
    ///
    /// Both shipped binary formats are read: the pinned `SKN2\0` layout and the older binary
    /// `SKIN\0` layout, whose pieces parse identically and whose record-based skinning section is
    /// transcoded into the same [`Skinning`] shape (KDR-102; see the module doc's "Magic
    /// dispatch"). The plain-text `"Skin "` format has its own third loader in the original
    /// ([ДИЗ 0x43BF40]'s `sub_458FB0`/`sub_459C30` branch) and stays
    /// [`SkinErrorKind::UnrecognizedMagic`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SkinError> {
        // Fewer than the magic's own 5 bytes is a truncation, whichever format follows — the
        // SKN2 reader always rejected it through `Cursor::take` and both corpus gates rely on
        // that outcome for sub-magic-length cuts.
        if bytes.len() < SKN2_MAGIC.len() {
            return Err(Parser {
                cursor: Cursor::new(name, bytes),
            }
            .cursor
            .error(0, SkinErrorKind::Truncated {
                field: "magic",
                needed: SKN2_MAGIC.len(),
                remaining: bytes.len(),
            }));
        }
        let parser = Parser {
            cursor: Cursor::new(name, bytes),
        };
        if bytes.starts_with(&SKN2_MAGIC) {
            parser.parse_skn2()
        } else if bytes.starts_with(&LEGACY_MAGIC) {
            parser.parse_legacy()
        } else {
            let mut got = [0u8; 5];
            got.copy_from_slice(&bytes[..5]);
            Err(parser.cursor.error(0, SkinErrorKind::UnrecognizedMagic { got }))
        }
    }

    /// Sum of every piece's vertex count — what `skinning`'s `bind_count` (and the sum of its
    /// bucket counts) must equal, checked while parsing.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.pieces.iter().map(|piece| piece.vertices.len()).sum()
    }

    /// Distinct non-empty bone names referenced by any bind record — the "node set" this format
    /// carries. **No transform and no parent is known from a `.SKIN` alone**; see the module doc.
    #[must_use]
    pub fn bone_names(&self) -> BTreeSet<&str> {
        self.skinning
            .binds
            .iter()
            .flat_map(|bind| bind.bone_slots.iter())
            .filter(|slot| !slot.is_empty())
            .map(String::as_str)
            .collect()
    }
}

/// A contextual `.SKIN` reader failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinError {
    pub name: String,
    pub offset: usize,
    pub kind: SkinErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkinErrorKind {
    /// Fewer bytes remain than the named field needs.
    Truncated {
        field: &'static str,
        needed: usize,
        remaining: usize,
    },
    /// The first 5 bytes are neither the pinned `SKN2\0` tag nor the legacy binary `SKIN\0` tag
    /// this reader reads (KDR-102). The remaining shipped format — the plain-text `"Skin "`
    /// variant, 2 files — has its own third loader in the original ([ДИЗ 0x43BF40]) and stays a
    /// distinguishable `Err` rather than a guess.
    UnrecognizedMagic { got: [u8; 5] },
    /// `sub_455D00` only reads geometry when `version == 0x8001`; every shipped `SKN2`-tagged file
    /// carries that value, so any other is treated as unsupported rather than silently read as
    /// empty.
    UnsupportedVersion { got: u32 },
    /// `payloadSize` (declared at offset `0x05`) must equal `fileSize - 9`.
    PayloadSizeMismatch { expected: usize, got: u32 },
    /// A piece's `indexCount` is not a multiple of 3 (not a triangle list).
    IndexCountNotAMultipleOfThree { piece: usize, got: u32 },
    /// A piece's index addresses a vertex that piece does not have.
    IndexOutOfRange {
        piece: usize,
        index: u16,
        vertex_count: u32,
    },
    /// A legacy skinning entry targets a `(piece, vertex)` that does not exist. The original
    /// throws `std::out_of_range` at the same spot ([ДИЗ 0x452450]'s
    /// `__stl_throw_out_of_range("vector")`); a corrupt file is refused, not approximated.
    InfluenceTargetOutOfRange {
        piece: u32,
        vertex: u32,
        piece_count: usize,
        vertex_count: u32,
    },
    /// `bindCount` must equal `Σ bucketCounts` (and, transitively, the total vertex count); see
    /// [`Skin::vertex_count`].
    BindCountMismatch { bucket_sum: u32, got: u32 },
    /// Bytes remain after every documented field has been read — the strongest evidence the format
    /// is understood exactly, not approximately: the corpus gate requires this to be zero everywhere
    /// a file is accepted at all.
    TrailingBytes { remaining: usize },
    /// A declared count exceeds this reader's sanity ceiling, refused before it drives an
    /// allocation. See the `MAX_*` constants for the corpus measurements each is sized against.
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
}

impl fmt::Display for SkinError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (offset 0x{:X}): ", self.name, self.offset)?;
        match &self.kind {
            SkinErrorKind::Truncated {
                field,
                needed,
                remaining,
            } => write!(
                formatter,
                "truncated reading {field}: need {needed} bytes, have {remaining}"
            ),
            SkinErrorKind::UnrecognizedMagic { got } => {
                write!(formatter, "not the SKN2 binary format (magic {got:02X?})")
            }
            SkinErrorKind::UnsupportedVersion { got } => {
                write!(formatter, "unsupported version 0x{got:X} (expected 0x8001)")
            }
            SkinErrorKind::PayloadSizeMismatch { expected, got } => write!(
                formatter,
                "payloadSize declares {got} bytes but the file holds {expected}"
            ),
            SkinErrorKind::IndexCountNotAMultipleOfThree { piece, got } => write!(
                formatter,
                "piece {piece}: indexCount {got} is not a multiple of 3"
            ),
            SkinErrorKind::IndexOutOfRange {
                piece,
                index,
                vertex_count,
            } => write!(
                formatter,
                "piece {piece}: index {index} outside {vertex_count} vertices"
            ),
            SkinErrorKind::InfluenceTargetOutOfRange {
                piece,
                vertex,
                piece_count,
                vertex_count,
            } => write!(
                formatter,
                "skinning entry targets vertex {vertex} of piece {piece} outside {piece_count} \
                 pieces / {vertex_count} vertices"
            ),
            SkinErrorKind::BindCountMismatch { bucket_sum, got } => write!(
                formatter,
                "bindCount {got} disagrees with the bucket counts' sum {bucket_sum}"
            ),
            SkinErrorKind::TrailingBytes { remaining } => {
                write!(formatter, "{remaining} trailing bytes")
            }
            SkinErrorKind::ResourceLimit { resource, limit } => {
                write!(formatter, "{resource} exceeds reader limit {limit}")
            }
        }
    }
}

impl Error for SkinError {}

struct Cursor<'a> {
    name: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(name: &'a str, bytes: &'a [u8]) -> Self {
        Self {
            name,
            bytes,
            pos: 0,
        }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn error(&self, offset: usize, kind: SkinErrorKind) -> SkinError {
        SkinError {
            name: self.name.to_owned(),
            offset,
            kind,
        }
    }

    fn take(&mut self, field: &'static str, len: usize) -> Result<&'a [u8], SkinError> {
        let start = self.pos;
        let remaining = self.remaining();
        if remaining < len {
            return Err(self.error(
                start,
                SkinErrorKind::Truncated {
                    field,
                    needed: len,
                    remaining,
                },
            ));
        }
        self.pos = start + len;
        Ok(&self.bytes[start..self.pos])
    }

    fn read_u32(&mut self, field: &'static str) -> Result<u32, SkinError> {
        let bytes = self.take(field, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u16(&mut self, field: &'static str) -> Result<u16, SkinError> {
        let bytes = self.take(field, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_f32(&mut self, field: &'static str) -> Result<f32, SkinError> {
        let bytes = self.take(field, 4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// `u32` length + raw bytes, no NUL — the string convention this format uses throughout
    /// (distinct from the archive readers' NUL-terminated C-strings).
    fn read_string(&mut self, field: &'static str) -> Result<String, SkinError> {
        let start = self.pos;
        let len = self.read_u32(field)? as usize;
        if len > MAX_NAME_BYTES {
            return Err(self.error(
                start,
                SkinErrorKind::ResourceLimit {
                    resource: field,
                    limit: MAX_NAME_BYTES,
                },
            ));
        }
        let bytes = self.take(field, len)?;
        // Shipped names are ASCII (material names, Biped bone identifiers); lossy UTF-8 keeps a
        // modded non-ASCII name readable instead of failing the whole file over it.
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

struct Parser<'a> {
    cursor: Cursor<'a>,
}

/// One legacy 28-byte skinning entry, decoded: the bone comes from the entry's record, the
/// target `(piece, vertex)` and the weight from the entry itself. The first dword (exporter
/// heap-pointer garbage, never read by the original loader) is dropped at decode time.
struct LegacyInfluence {
    bone: String,
    offset: [f32; 3],
    weight: f32,
}

impl Parser<'_> {
    /// The SKN2 path: magic already dispatched, parse the pinned layout ([`Skin::parse`]'s
    /// documented behavior, unchanged).
    fn parse_skn2(mut self) -> Result<Skin, SkinError> {
        self.cursor.take("magic", 5)?;
        let (payload_size, version) = self.parse_header()?;
        let pieces = self.parse_pieces()?;
        let skinning = self.parse_skinning(&pieces)?;
        self.finish(payload_size, version, pieces, skinning)
    }

    /// The legacy binary path (KDR-102): same header and per-piece layout — the original reads
    /// the pieces through the SAME `sub_4B2140` call in both branches ([ДИЗ 0x456280]) — then
    /// the record-based skinning section, transcoded into the SKN2 runtime shape the way the
    /// original's own transcode ([ПСК 0x454B60] + [ДИЗ 0x452450..0x452CD0]) builds it.
    fn parse_legacy(mut self) -> Result<Skin, SkinError> {
        self.cursor.take("magic", 5)?;
        let (payload_size, version) = self.parse_header()?;
        let pieces = self.parse_pieces()?;
        let skinning = self.parse_legacy_skinning(&pieces)?;
        self.finish(payload_size, version, pieces, skinning)
    }

    /// The two fields both formats share after the magic: `payloadSize` (validated against the
    /// real remaining length) and the version both readers gate geometry on.
    fn parse_header(&mut self) -> Result<(u32, u32), SkinError> {
        let payload_size_offset = self.cursor.pos;
        let payload_size = self.cursor.read_u32("payloadSize")?;
        let expected_payload_size = self.cursor.bytes.len() - self.cursor.pos;
        if payload_size as usize != expected_payload_size {
            return Err(self.cursor.error(
                payload_size_offset,
                SkinErrorKind::PayloadSizeMismatch {
                    expected: expected_payload_size,
                    got: payload_size,
                },
            ));
        }

        let version_offset = self.cursor.pos;
        let version = self.cursor.read_u32("version")?;
        if version != VERSION {
            return Err(self.cursor.error(
                version_offset,
                SkinErrorKind::UnsupportedVersion { got: version },
            ));
        }
        Ok((payload_size, version))
    }

    /// Both formats' piece section: `sub_4B2140`'s loop, byte-identical on disk.
    fn parse_pieces(&mut self) -> Result<Vec<SkinPiece>, SkinError> {
        let piece_count = self.read_bounded_count("pieceCount", MAX_PIECES)?;
        let mut pieces = Vec::with_capacity(piece_count);
        for index in 0..piece_count {
            pieces.push(self.parse_piece(index)?);
        }
        Ok(pieces)
    }

    /// The shared tail: EOF exactness, then the assembled [`Skin`].
    fn finish(
        mut self,
        payload_size: u32,
        version: u32,
        pieces: Vec<SkinPiece>,
        skinning: Skinning,
    ) -> Result<Skin, SkinError> {
        if self.cursor.remaining() != 0 {
            let offset = self.cursor.pos;
            return Err(self.cursor.error(
                offset,
                SkinErrorKind::TrailingBytes {
                    remaining: self.cursor.remaining(),
                },
            ));
        }
        Ok(Skin {
            payload_size,
            version,
            pieces,
            skinning,
        })
    }

    /// The legacy skinning section (`sub_456190`/`sub_456070`): `u32 recordCount`, then records
    /// of one bone name plus raw 28-byte entries. Each entry carries its own `(piece, vertex)`
    /// target ([ДАН]: per-vertex weights sum to 1.0 across the whole shipped legacy corpus), so
    /// the transcoded [`Skinning`] groups entries per vertex into one bind with as many slots as
    /// the vertex has influences, in file order — mirroring the original's bucket builders
    /// ([ПСК 0x454B60], [ДИЗ 0x452450..0x452CD0]).
    ///
    /// Two measured corpus facts are pinned as behavior, not error: a vertex with MORE than five
    /// influences gets no bind at all (the original has bucket builders only for k = 1..5, so it
    /// leaves exactly such vertices unbound and renders them at the origin — one shipped vertex
    /// in `businesswoman.SKIN` is the corpus's only instance), and `blockB` comes out as the
    /// per-bucket offset table (exclusive prefix sums of the bucket counts) the transcode writes
    /// next to the bucket counts; `aux` has no legacy source and stays zero. Both fields stay
    /// uninterpreted by everything downstream. The 28-byte entries' first dword is exporter
    /// garbage (heap pointers in the shipped files) the original never reads; it is dropped.
    fn parse_legacy_skinning(&mut self, pieces: &[SkinPiece]) -> Result<Skinning, SkinError> {
        let record_count = self.read_bounded_count("legacy.recordCount", MAX_BIND_COUNT)?;
        // BTreeMap so the transcoded binds come out in a deterministic ascending (piece, vertex)
        // order. The original's bind order differs (bucket-major, file order within a bucket);
        // rendering accumulates each vertex independently, so the order carries no behavior
        // ([ВЫВ] — `SkinMesh::build` maps each bind to its own vertex).
        let mut grouped: BTreeMap<(u32, u32), Vec<LegacyInfluence>> = BTreeMap::new();
        for _ in 0..record_count {
            let bone = self.cursor.read_string("legacy.bone")?;
            let entry_count = self.read_bounded_count("legacy.entryCount", MAX_BIND_COUNT)?;
            for _ in 0..entry_count {
                let bytes = self.cursor.take("legacy.entry", LEGACY_ENTRY_BYTES)?;
                let read_u32 = |at: usize| {
                    u32::from_le_bytes([
                        bytes[at],
                        bytes[at + 1],
                        bytes[at + 2],
                        bytes[at + 3],
                    ])
                };
                let read_f32 = |at: usize| {
                    f32::from_le_bytes([
                        bytes[at],
                        bytes[at + 1],
                        bytes[at + 2],
                        bytes[at + 3],
                    ])
                };
                let piece = read_u32(LEGACY_ENTRY_PIECE_OFFSET);
                let vertex = read_u32(LEGACY_ENTRY_VERTEX_OFFSET);
                let vertex_count = pieces.get(piece as usize).map_or(
                    // A target naming a piece that does not exist has no vertex count to report;
                    // surface the piece index itself through the same error.
                    0,
                    |piece| piece.vertices.len(),
                );
                if piece as usize >= pieces.len() || vertex as usize >= vertex_count {
                    return Err(self.cursor.error(
                        self.cursor.pos,
                        SkinErrorKind::InfluenceTargetOutOfRange {
                            piece,
                            vertex,
                            piece_count: pieces.len(),
                            vertex_count: vertex_count as u32,
                        },
                    ));
                }
                grouped
                    .entry((piece, vertex))
                    .or_default()
                    .push(LegacyInfluence {
                        bone: bone.clone(),
                        offset: [read_f32(4), read_f32(8), read_f32(12)],
                        weight: read_f32(16),
                    });
            }
        }

        let mut bucket_counts = [0u32; INFLUENCE_BUCKETS];
        let mut weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS] = Default::default();
        let mut binds = Vec::new();
        for ((piece, vertex), influences) in grouped {
            let influence_count = influences.len();
            // `SkinMesh::build` reads the bone slots as a prefix: k filled slots select the k-
            // influence weight bucket. The original's transcode has builders for k = 1..5 only
            // and leaves vertices beyond that unbound — reproduced here by skipping them.
            if influence_count == 0 || influence_count > INFLUENCE_BUCKETS {
                continue;
            }
            bucket_counts[influence_count - 1] += 1;
            let mut bone_slots: [String; BONE_SLOTS] = Default::default();
            let mut entry = Vec::with_capacity(5 * influence_count);
            for (slot_index, influence) in influences.into_iter().enumerate() {
                bone_slots[slot_index] = influence.bone;
                entry.extend_from_slice(&[
                    influence.offset[0],
                    influence.offset[1],
                    influence.offset[2],
                    influence.weight,
                    // The fifth float: the original's builder writes an explicit zero here
                    // ([ДИЗ 0x452450] `*(a5 + 4*v20 + 16) = 0`), bit-exact zero on the whole
                    // shipped SKN2 corpus too.
                    0.0,
                ]);
            }
            weight_blocks[influence_count - 1].push(entry);
            binds.push(BoneBind {
                bone_slots,
                pad0: piece,
                pad1: vertex,
            });
        }

        // `blockB` as the transcode builds it: running offsets ahead of each bucket
        // ([ПСК 0x454B60] writes the cumulative sums following the bucket counts).
        let mut block_b = [0u32; INFLUENCE_BUCKETS];
        let mut running_total = 0u32;
        for (slot, count) in block_b.iter_mut().zip(bucket_counts) {
            *slot = running_total;
            running_total += count;
        }

        Ok(Skinning {
            bucket_counts,
            block_b,
            // No legacy field feeds `aux`; nothing downstream reads it.
            aux: 0,
            weight_blocks,
            binds,
        })
    }

    /// Reads a `u32` count and rejects it (before it drives any allocation) if it exceeds `limit`.
    fn read_bounded_count(
        &mut self,
        field: &'static str,
        limit: usize,
    ) -> Result<usize, SkinError> {
        let offset = self.cursor.pos;
        let count = self.cursor.read_u32(field)? as usize;
        if count > limit {
            return Err(self.cursor.error(
                offset,
                SkinErrorKind::ResourceLimit {
                    resource: field,
                    limit,
                },
            ));
        }
        Ok(count)
    }

    fn parse_piece(&mut self, piece_index: usize) -> Result<SkinPiece, SkinError> {
        let name = self.cursor.read_string("piece.name")?;

        let vertex_count = self.read_bounded_count("piece.vertexCount", MAX_VERTICES_PER_PIECE)?;
        let mut vertices = Vec::with_capacity(vertex_count);
        for _ in 0..vertex_count {
            let bytes = self.cursor.take("piece.vertex", VERTEX_BYTES)?;
            let f = |at: usize| -> f32 {
                f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
            };
            vertices.push(SkinVertex {
                position: [f(0), f(4), f(8)],
                normal: [f(12), f(16), f(20)],
                uv: [f(24), f(28)],
            });
        }

        let index_count_offset = self.cursor.pos;
        let index_count = self.read_bounded_count("piece.indexCount", MAX_INDICES_PER_PIECE)?;
        if index_count % 3 != 0 {
            return Err(self.cursor.error(
                index_count_offset,
                SkinErrorKind::IndexCountNotAMultipleOfThree {
                    piece: piece_index,
                    got: index_count as u32,
                },
            ));
        }
        let mut indices = Vec::with_capacity(index_count);
        for _ in 0..index_count {
            let offset = self.cursor.pos;
            let index = self.cursor.read_u16("piece.index")?;
            if u32::from(index) >= vertex_count as u32 {
                return Err(self.cursor.error(
                    offset,
                    SkinErrorKind::IndexOutOfRange {
                        piece: piece_index,
                        index,
                        vertex_count: vertex_count as u32,
                    },
                ));
            }
            indices.push(index);
        }

        Ok(SkinPiece {
            name,
            vertices,
            indices,
        })
    }

    fn parse_skinning(&mut self, pieces: &[SkinPiece]) -> Result<Skinning, SkinError> {
        let mut bucket_counts = [0u32; INFLUENCE_BUCKETS];
        for slot in &mut bucket_counts {
            *slot = self.cursor.read_u32("skinning.bucketCounts")?;
        }
        let mut block_b = [0u32; INFLUENCE_BUCKETS];
        for slot in &mut block_b {
            *slot = self.cursor.read_u32("skinning.blockB")?;
        }
        let aux = self.cursor.read_u32("skinning.aux")?;

        // Default::default() on an array of Vecs needs a manual build (Vec is not Copy).
        let mut weight_blocks: [Vec<SkinWeightEntry>; INFLUENCE_BUCKETS] = Default::default();
        for (influence_index, block) in weight_blocks.iter_mut().enumerate() {
            let count = bucket_counts[influence_index] as usize;
            if count > MAX_BIND_COUNT {
                return Err(self.cursor.error(
                    self.cursor.pos,
                    SkinErrorKind::ResourceLimit {
                        resource: "skinning.bucketCounts",
                        limit: MAX_BIND_COUNT,
                    },
                ));
            }
            let floats_per_entry = 5 * (influence_index + 1);
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let mut entry = Vec::with_capacity(floats_per_entry);
                for _ in 0..floats_per_entry {
                    entry.push(self.cursor.read_f32("skinning.weightBlock")?);
                }
                entries.push(entry);
            }
            *block = entries;
        }

        // `SKN2-FORMAT.md` pins TWO equalities that the corpus measurement (all 540 shipped `SKN2`
        // files, including the 241 with more than one piece) found always hold together:
        // `bindCount == Σ bucketCounts` and both `== ` the total vertex count summed across every
        // piece. Checked as one condition rather than two separate ones: on real data the two
        // right-hand sides are themselves always equal, so testing them one at a time would let a
        // broken check on either side hide behind the other still catching the same bad input.
        let bind_count_offset = self.cursor.pos;
        let bind_count = self.read_bounded_count("skinning.bindCount", MAX_BIND_COUNT)?;
        let bucket_sum: u32 = bucket_counts.iter().sum();
        let total_piece_vertices: usize = pieces.iter().map(|piece| piece.vertices.len()).sum();
        if bind_count as u32 != bucket_sum || bind_count != total_piece_vertices {
            return Err(self.cursor.error(
                bind_count_offset,
                SkinErrorKind::BindCountMismatch {
                    bucket_sum,
                    got: bind_count as u32,
                },
            ));
        }

        let mut binds = Vec::with_capacity(bind_count);
        for _ in 0..bind_count {
            let mut bone_slots: [String; BONE_SLOTS] = Default::default();
            for slot in &mut bone_slots {
                *slot = self.cursor.read_string("skinning.boneSlot")?;
            }
            let pad0 = self.cursor.read_u32("skinning.pad0")?;
            let pad1 = self.cursor.read_u32("skinning.pad1")?;
            binds.push(BoneBind {
                bone_slots,
                pad0,
                pad1,
            });
        }

        Ok(Skinning {
            bucket_counts,
            block_b,
            aux,
            weight_blocks,
            binds,
        })
    }
}
