//! Tests for `kdgame::model::skn2` — the `.SKIN` (`SKN2`) reader.
//!
//! Synthetic-byte tests exercise every branch (magic dispatch, truncation, the three structural
//! consistency checks, resource limits) against hand-built buffers, since the pinned format
//! (`crates/vis_mesh/recon/SKN2-FORMAT.md`) is small enough to construct exactly. The corpus test at
//! the bottom is the real gate: every shipped `.SKIN` under the proprietary game tree, read to exact
//! EOF or rejected as a distinguishable non-`SKN2` magic, with exact counts pinned so a regression in
//! either direction shows up as a changed number.

use kdgame::model::skn2::{Skin, SkinErrorKind};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------------
// Byte builder: assembles a well-formed (or deliberately broken) `.SKIN` buffer field by field,
// mirroring `crates/vis_mesh/recon/SKN2-FORMAT.md` exactly so each test can break exactly one field.
// ---------------------------------------------------------------------------------------------

fn u32_le(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

fn push_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.extend_from_slice(&u32_le(value));
}

fn push_u16(buffer: &mut Vec<u8>, value: u16) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_f32(buffer: &mut Vec<u8>, value: f32) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_string(buffer: &mut Vec<u8>, value: &str) {
    push_u32(buffer, value.len() as u32);
    buffer.extend_from_slice(value.as_bytes());
}

struct VertexSpec {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

fn push_vertex(buffer: &mut Vec<u8>, vertex: &VertexSpec) {
    for component in vertex.position {
        push_f32(buffer, component);
    }
    for component in vertex.normal {
        push_f32(buffer, component);
    }
    for component in vertex.uv {
        push_f32(buffer, component);
    }
}

struct PieceSpec {
    name: &'static str,
    vertices: Vec<VertexSpec>,
    indices: Vec<u16>,
}

fn push_piece(buffer: &mut Vec<u8>, piece: &PieceSpec) {
    push_string(buffer, piece.name);
    push_u32(buffer, piece.vertices.len() as u32);
    for vertex in &piece.vertices {
        push_vertex(buffer, vertex);
    }
    push_u32(buffer, piece.indices.len() as u32);
    for index in &piece.indices {
        push_u16(buffer, *index);
    }
}

/// One `bindCount` bind record: bone names go in slot 0.. in order, remaining slots empty, as the
/// shipped corpus does (`SKN2-FORMAT.md`'s bone/node set note).
fn push_bind(buffer: &mut Vec<u8>, bones: &[&str]) {
    assert!(bones.len() <= 5);
    for slot in 0..5 {
        push_string(buffer, bones.get(slot).copied().unwrap_or(""));
    }
    push_u32(buffer, 0); // pad0
    push_u32(buffer, 0); // pad1
}

/// Builds a complete, internally-consistent `.SKIN` buffer: pieces (whose combined vertex count
/// becomes `bindCount`) each skinned to exactly one bone (`bucketCounts = [total, 0, 0, 0, 0]`), one
/// bind record per vertex naming that piece's bone in slot 0.
fn build_valid_skin(pieces: &[PieceSpec], bone_per_vertex: &str) -> Vec<u8> {
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x8001); // version
    push_u32(&mut payload, pieces.len() as u32); // pieceCount
    for piece in pieces {
        push_piece(&mut payload, piece);
    }
    let total_vertices: usize = pieces.iter().map(|piece| piece.vertices.len()).sum();

    // Skinning section: every vertex has exactly 1 influence, so only bucket 0 is populated.
    push_u32(&mut payload, total_vertices as u32); // bucketCounts[0]
    for _ in 1..5 {
        push_u32(&mut payload, 0); // bucketCounts[1..5]
    }
    for _ in 0..5 {
        push_u32(&mut payload, 0); // blockB[0..5], uninterpreted
    }
    push_u32(&mut payload, 0); // aux, uninterpreted
    for _ in 0..total_vertices {
        // 5 floats for the one influence.
        for value in [1.0f32, 0.0, 0.0, 0.0, 1.0] {
            push_f32(&mut payload, value);
        }
    }
    push_u32(&mut payload, total_vertices as u32); // bindCount
    for _ in 0..total_vertices {
        push_bind(&mut payload, &[bone_per_vertex]);
    }

    finalize(payload)
}

/// Wraps a fully-assembled payload (everything after `payloadSize`) with the magic and a correct
/// `payloadSize`, so callers can inject trailing garbage into `payload` itself and still get a file
/// whose declared size matches its real size (isolating the trailing-bytes check from the
/// payload-size check).
fn finalize(payload: Vec<u8>) -> Vec<u8> {
    finalize_with_magic(b"SKN2\0", payload)
}

/// Same frame with a caller-chosen magic — the legacy builder needs the `"SKIN\0"` tag, and the
/// dispatch test needs both spellings of the same payload.
fn finalize_with_magic(magic: &[u8; 5], payload: Vec<u8>) -> Vec<u8> {
    let mut buffer = Vec::new();
    buffer.extend_from_slice(magic);
    push_u32(&mut buffer, payload.len() as u32);
    buffer.extend_from_slice(&payload);
    buffer
}

fn one_vertex_piece(name: &'static str) -> PieceSpec {
    PieceSpec {
        name,
        vertices: vec![VertexSpec {
            position: [1.0, 2.0, 3.0],
            normal: [0.0, 0.0, 1.0],
            uv: [0.5, 0.5],
        }],
        indices: vec![],
    }
}

// ---------------------------------------------------------------------------------------------
// Synthetic-byte tests
// ---------------------------------------------------------------------------------------------

/// Mutation coverage: reverting `Parser::parse_piece`'s vertex `position`/`normal`/`uv` field order
/// (e.g. swapping the normal and uv reads) makes this fail, since the values are checked against the
/// exact floats the builder wrote, not just "some floats came back".
#[test]
fn parses_a_minimal_single_piece_file_to_exact_eof() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![
            VertexSpec {
                position: [1.0, 2.0, 3.0],
                normal: [0.0, 0.0, 1.0],
                uv: [0.25, 0.75],
            },
            VertexSpec {
                position: [4.0, 5.0, 6.0],
                normal: [1.0, 0.0, 0.0],
                uv: [1.0, 0.0],
            },
        ],
        indices: vec![0, 1, 0],
    };
    let bytes = build_valid_skin(&[piece], "Bip01 Spine");
    let skin = Skin::parse("test", &bytes).expect("valid minimal file parses");

    assert_eq!(skin.version, 0x8001);
    assert_eq!(skin.pieces.len(), 1);
    let piece = &skin.pieces[0];
    assert_eq!(piece.name, "mat");
    assert_eq!(piece.vertices.len(), 2);
    assert_eq!(piece.vertices[0].position, [1.0, 2.0, 3.0]);
    assert_eq!(piece.vertices[0].normal, [0.0, 0.0, 1.0]);
    assert_eq!(piece.vertices[0].uv, [0.25, 0.75]);
    assert_eq!(piece.vertices[1].position, [4.0, 5.0, 6.0]);
    assert_eq!(piece.indices, vec![0, 1, 0]);
    assert_eq!(skin.vertex_count(), 2);
    assert_eq!(skin.skinning.bucket_counts, [2, 0, 0, 0, 0]);
    assert_eq!(skin.skinning.binds.len(), 2);
    assert_eq!(
        skin.bone_names(),
        std::collections::BTreeSet::from(["Bip01 Spine"])
    );
}

/// `Vehicles/drone.SKIN` ships pieces with 0 vertices and 0 indices; the reader must accept that as
/// valid data, not reject it. Mutation coverage: a `vertices.is_empty()` special-case error would
/// fail this.
#[test]
fn accepts_an_empty_piece() {
    let empty = PieceSpec {
        name: "empty_piece",
        vertices: vec![],
        indices: vec![],
    };
    let bytes = build_valid_skin(&[empty, one_vertex_piece("real_piece")], "Bip01 Pelvis");
    let skin = Skin::parse("test", &bytes).expect("empty piece is valid data");
    assert_eq!(skin.pieces.len(), 2);
    assert!(skin.pieces[0].vertices.is_empty());
    assert!(skin.pieces[0].indices.is_empty());
    assert_eq!(skin.pieces[1].vertices.len(), 1);
}

/// Mutation coverage: dropping the length check in `Cursor::take` (reading past the buffer) would
/// panic instead of returning this error; each cut point lands inside a different field.
///
/// Every truncated buffer also gets its `payloadSize` field patched to match the shortened length
/// (where the field itself survives the cut). Without that, `payloadSize`'s own consistency check
/// would catch every cut past offset 9 by itself, and the deeper per-field `Cursor::take` guards
/// this test exists to cover would never actually run.
#[test]
fn truncated_input_is_rejected_at_every_stage_not_a_panic() {
    let bytes = build_valid_skin(&[one_vertex_piece("mat")], "Bip01 Head");
    for cut in [0, 3, 5, 9, 12, 16, 20, 40, bytes.len() - 1] {
        let cut = cut.min(bytes.len());
        let mut truncated = bytes[..cut].to_vec();
        if cut >= 9 {
            let payload_len = (cut - 9) as u32;
            truncated[5..9].copy_from_slice(&u32_le(payload_len));
        }
        let error = Skin::parse("test", &truncated).expect_err("truncated input must not parse");
        assert!(
            matches!(error.kind, SkinErrorKind::Truncated { .. }),
            "cut at {cut}: expected Truncated, got {:?}",
            error.kind
        );
    }
}

/// Covers the module doc's central claim: a `"Skin "`-magic file (the one shipped legacy example) is
/// rejected as a distinguishable different-format outcome, not parsed and not a panic.
///
/// Mutation coverage: comparing only the first 4 bytes of the magic (dropping the explicit NUL)
/// would make this pass by accident since `b"Skin "[..4] != b"SKN2"` anyway, so a second assertion
/// below pins the exact 5 bytes returned.
#[test]
fn rejects_the_legacy_text_magic_as_a_distinct_outcome() {
    let mut bytes = b"Skin version:0.200000\n".to_vec();
    bytes.extend_from_slice(b"PartsNumber:1\nMaterial:x\n");
    let error = Skin::parse("chmo", &bytes).expect_err("legacy magic must not parse as SKN2");
    match error.kind {
        SkinErrorKind::UnrecognizedMagic { got } => assert_eq!(&got, b"Skin "),
        other => panic!("expected UnrecognizedMagic, got {other:?}"),
    }
}

/// The `"SKIN\0"` magic shares its first four bytes with `"SKN2\0"`, so a naive 4-byte-only
/// magic check would read a legacy file through the SKN2 layout and silently produce plausible,
/// wrong data for the tail (the formats genuinely diverge in the skinning section). KDR-102: the
/// reader now READS this magic — through the legacy layout, not the SKN2 one — so this pins the
/// dispatch two ways: a structurally SKN2-shaped payload (piece "mat", 1 vertex, no indices)
/// stamped with the `"SKIN\0"` tag parses as legacy (its SKN2 skinning bytes misread as records
/// must fail STRUCTURALLY, with a real error, not a panic and not a magic rejection), while the
/// same payload stamped `"SKN2\0"` parses cleanly.
#[test]
fn the_skin_binary_magic_dispatches_to_the_legacy_layout_not_the_skn2_one() {
    let piece = one_vertex_piece("mat");
    let skn2_bytes = build_valid_skin(&[piece], "Bip01 Head");

    // As SKN2: clean parse, as always.
    Skin::parse("skn2", &skn2_bytes).expect("SKN2\\0-stamped payload parses as SKN2");

    // As legacy: the SKN2 skinning section (bucketCounts/blockB/aux/weights/bindCount/binds)
    // misread as recordCount + records must produce a real reader error.
    let mut legacy_bytes = skn2_bytes.clone();
    legacy_bytes[0..5].copy_from_slice(b"SKIN\0");
    let error = Skin::parse("legacy", &legacy_bytes)
        .expect_err("SKN2 bytes misread through the legacy layout must not parse cleanly");
    assert!(
        !matches!(error.kind, SkinErrorKind::UnrecognizedMagic { .. }),
        "the magic was accepted; the failure must come from the legacy layout itself"
    );
    assert!(
        matches!(
            error.kind,
            SkinErrorKind::Truncated { .. }
                | SkinErrorKind::TrailingBytes { .. }
                | SkinErrorKind::InfluenceTargetOutOfRange { .. }
        ),
        "expected a structural legacy-layout error, got {:?}",
        error.kind
    );
}

/// Mutation coverage: deleting the version gate would make this either panic (misreading pieceCount
/// as pieces worth of geometry that isn't there) or silently accept a version the original does not
/// read geometry for.
#[test]
fn rejects_an_unsupported_version() {
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x9999); // wrong version
    push_u32(&mut payload, 0); // pieceCount
    let bytes = finalize(payload);
    let error = Skin::parse("test", &bytes).expect_err("wrong version must be rejected");
    match error.kind {
        SkinErrorKind::UnsupportedVersion { got } => assert_eq!(got, 0x9999),
        other => panic!("expected UnsupportedVersion, got {other:?}"),
    }
}

/// Mutation coverage: removing this check would let a file with a lied-about `payloadSize` (which
/// the original both writes and — per the format doc — validates) parse as if the size were
/// trustworthy.
#[test]
fn rejects_a_payload_size_that_disagrees_with_the_real_file_size() {
    let mut bytes = build_valid_skin(&[one_vertex_piece("mat")], "Bip01 Head");
    // Corrupt the payloadSize field (bytes 5..9) without changing the file's real length.
    bytes[5..9].copy_from_slice(&u32_le(999_999));
    let error = Skin::parse("test", &bytes).expect_err("mismatched payloadSize must be rejected");
    match error.kind {
        SkinErrorKind::PayloadSizeMismatch { got, .. } => assert_eq!(got, 999_999),
        other => panic!("expected PayloadSizeMismatch, got {other:?}"),
    }
}

/// Mutation coverage: dropping the `% 3` check would let a non-triangle-list index count through,
/// which would then either desync the cursor for every field that follows or panic reading past EOF.
#[test]
fn rejects_an_index_count_that_is_not_a_multiple_of_three() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![VertexSpec {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
        }],
        indices: vec![0, 0], // 2 indices: not a multiple of 3
    };
    let bytes = build_valid_skin(&[piece], "Bip01 Head");
    let error = Skin::parse("test", &bytes).expect_err("indexCount % 3 != 0 must be rejected");
    match error.kind {
        SkinErrorKind::IndexCountNotAMultipleOfThree { piece, got } => {
            assert_eq!(piece, 0);
            assert_eq!(got, 2);
        }
        other => panic!("expected IndexCountNotAMultipleOfThree, got {other:?}"),
    }
}

/// Mutation coverage: dropping the `index < vertex_count` check is exactly the class of bug the
/// `general/basis` reader guards against too (`level/document.rs`'s `BasisIndexOutOfBounds`) -- an
/// out-of-range index must be a hard error, not a panic on a later out-of-bounds vertex lookup by
/// some downstream consumer.
#[test]
fn rejects_an_index_outside_the_piece_vertex_count() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![VertexSpec {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
        }],
        indices: vec![0, 0, 1], // only vertex 0 exists
    };
    let bytes = build_valid_skin(&[piece], "Bip01 Head");
    let error = Skin::parse("test", &bytes).expect_err("out-of-range index must be rejected");
    match error.kind {
        SkinErrorKind::IndexOutOfRange {
            piece,
            index,
            vertex_count,
        } => {
            assert_eq!(piece, 0);
            assert_eq!(index, 1);
            assert_eq!(vertex_count, 1);
        }
        other => panic!("expected IndexOutOfRange, got {other:?}"),
    }
}

/// Mutation coverage: removing this cross-check would silently accept a `bindCount` that disagrees
/// with the bucket counts it is supposed to sum to -- the corpus measurement behind this reader found
/// the two always agree on all 540 shipped `SKN2` files, so a divergence is a corrupt or
/// misunderstood file, not something to shrug past.
#[test]
fn rejects_a_bind_count_that_disagrees_with_the_bucket_sum() {
    // Built by hand (rather than corrupting `build_valid_skin`'s output in place) because the
    // bind record's bone-name strings are variable-length, so `bindCount`'s byte offset cannot be
    // computed from the total file length alone.
    let piece = one_vertex_piece("mat");
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x8001); // version
    push_u32(&mut payload, 1); // pieceCount
    push_piece(&mut payload, &piece);
    push_u32(&mut payload, 1); // bucketCounts[0]: the one vertex has 1 influence
    for _ in 1..5 {
        push_u32(&mut payload, 0);
    }
    for _ in 0..5 {
        push_u32(&mut payload, 0); // blockB
    }
    push_u32(&mut payload, 0); // aux
    for value in [1.0f32, 0.0, 0.0, 0.0, 1.0] {
        push_f32(&mut payload, value); // the bucket-0 entry
    }
    push_u32(&mut payload, 2); // bindCount: LIES -- bucketCounts sums to 1, not 2
                               // No bind records follow: the mismatch must be caught from the count alone, before the reader
                               // ever tries to read a record that was never written.
    let bytes = finalize(payload);

    let error =
        Skin::parse("test", &bytes).expect_err("bindCount/bucket mismatch must be rejected");
    match error.kind {
        SkinErrorKind::BindCountMismatch { bucket_sum, got } => {
            assert_eq!(bucket_sum, 1);
            assert_eq!(got, 2);
        }
        other => panic!("expected BindCountMismatch, got {other:?}"),
    }
}

/// Mutation coverage: an EOF check that only fires when there are MANY trailing bytes (an
/// off-by-something) would miss the single-byte case this test targets.
#[test]
fn rejects_a_single_trailing_byte() {
    let mut bytes = build_valid_skin(&[one_vertex_piece("mat")], "Bip01 Head");
    bytes.push(0xAB);
    // Restore payloadSize consistency so this test isolates the trailing-bytes check from the
    // payload-size check (both are real checks, but this test wants exactly one of them to fire).
    let new_payload_len = (bytes.len() - 9) as u32;
    bytes[5..9].copy_from_slice(&u32_le(new_payload_len));
    let error = Skin::parse("test", &bytes).expect_err("trailing byte must be rejected");
    match error.kind {
        SkinErrorKind::TrailingBytes { remaining } => assert_eq!(remaining, 1),
        other => panic!("expected TrailingBytes, got {other:?}"),
    }
}

/// Mutation coverage: raising or deleting the `pieceCount` resource limit would let a hostile count
/// (declared far larger than any shipped file, with no data behind it) drive a huge allocation
/// instead of failing immediately.
#[test]
fn rejects_a_piece_count_beyond_the_resource_limit_without_reading_further() {
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x8001); // version
    push_u32(&mut payload, u32::MAX); // pieceCount: absurd, no piece data follows
    let bytes = finalize(payload);
    let error = Skin::parse("test", &bytes).expect_err("absurd pieceCount must be rejected");
    match error.kind {
        SkinErrorKind::ResourceLimit { resource, .. } => assert_eq!(resource, "pieceCount"),
        other => panic!("expected ResourceLimit, got {other:?}"),
    }
}

/// Mutation coverage: a `bone_names()` that does not filter empty slots would report an unused-slot
/// count as if it were a bone; one that does not deduplicate across bind records would over-count.
#[test]
fn bone_names_deduplicates_across_vertices_and_skips_empty_slots() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![
            VertexSpec {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0; 2],
            },
            VertexSpec {
                position: [1.0; 3],
                normal: [0.0; 3],
                uv: [0.0; 2],
            },
        ],
        indices: vec![],
    };
    // Build by hand so the two vertices can carry different bones (the `build_valid_skin` helper
    // gives every vertex the same one).
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x8001);
    push_u32(&mut payload, 1); // pieceCount
    push_piece(&mut payload, &piece);
    push_u32(&mut payload, 2); // bucketCounts[0]: both vertices have 1 influence
    for _ in 1..5 {
        push_u32(&mut payload, 0);
    }
    for _ in 0..5 {
        push_u32(&mut payload, 0); // blockB
    }
    push_u32(&mut payload, 0); // aux
    for _ in 0..2 {
        for value in [1.0f32, 0.0, 0.0, 0.0, 1.0] {
            push_f32(&mut payload, value);
        }
    }
    push_u32(&mut payload, 2); // bindCount
    push_bind(&mut payload, &["Bip01 Spine"]);
    push_bind(&mut payload, &["Bip01 Spine", "Bip01 Neck"]); // second slot also filled
    let bytes = finalize(payload);

    let skin = Skin::parse("test", &bytes).expect("valid hand-built file parses");
    assert_eq!(
        skin.bone_names(),
        std::collections::BTreeSet::from(["Bip01 Spine", "Bip01 Neck"]),
        "duplicate 'Bip01 Spine' across both records must collapse to one entry, and the empty \
         slots on the first record must not appear at all"
    );
}

// ---------------------------------------------------------------------------------------------
// Real-data corpus gate
// ---------------------------------------------------------------------------------------------

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Recursively collects every `.SKIN`-suffixed file (case-insensitive, as the shipped tree mixes
/// `.SKIN` and `.skin`) under `root`. No `WalkDir` dependency in this crate, so this is hand-rolled;
/// small enough not to need one for 614 files.
fn find_skin_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skin_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skin"))
        {
            out.push(path);
        }
    }
}

/// The real gate: every `.SKIN` file across the WHOLE shipped tree (not just the 203-file
/// `datavz/**/Skins/` subset the format document scoped its own validation to), read to exact EOF
/// or rejected as a distinguishable foreign magic.
///
/// Numbers below are measured, not copied from the format document: a Python byte-follower mirroring
/// this exact algorithm was run over the real corpus before this reader was written, to know what to
/// expect. They diverge from the document's own count in two ways worth calling out explicitly:
/// the full tree holds 614 files (not the document's 203-file scope), and it contains a THIRD
/// format, the legacy binary `"SKIN\0"` (72 files, all under the separate
/// `kdr_animations/Animations/Skins/**` tree the document never examined), on top of the document's
/// one known `"Skin "`-magic file — except the real corpus has TWO such files, not one
/// (`Vehicles/chmo.SKIN` and `kdr_animations/Animations/anims/items/reactor_small.SKIN`).
///
/// KDR-102 taught the reader the legacy binary layout (same header + pieces, record-based
/// skinning section transcoded into the SKN2 shape), so those 72 files now parse: the split is
/// 612 parsed / 2 text-magic rejections.
#[test]
fn every_shipped_skin_file_is_read_to_exact_eof_or_rejected_as_a_distinct_format() {
    let root = game_dir().join("Data_unpacked");
    if !root.is_dir() {
        eprintln!("skip: KDR .SKIN corpus unavailable ({})", root.display());
        return;
    }
    let mut files = Vec::new();
    find_skin_files(&root, &mut files);
    files.sort();

    assert_eq!(files.len(), 614, "expected 614 shipped .SKIN files total");

    let mut parsed_ok = 0usize;
    let mut parsed_legacy = 0usize; // "SKIN\0", transcoded into the SKN2 shape
    let mut rejected_legacy_text_magic = 0usize; // "Skin "
    let mut rejected_other = Vec::new();
    let mut other_errors = Vec::new();

    let mut max_pieces = 0usize;
    let mut max_vertices_in_a_piece = 0usize;
    let mut max_indices_in_a_piece = 0usize;
    let mut max_bind_count = 0usize;

    for path in &files {
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let name = path.to_string_lossy();
        match Skin::parse(&name, &bytes) {
            Ok(skin) => {
                parsed_ok += 1;
                if &bytes[..5] == b"SKIN\0" {
                    parsed_legacy += 1;
                }
                max_pieces = max_pieces.max(skin.pieces.len());
                for piece in &skin.pieces {
                    max_vertices_in_a_piece = max_vertices_in_a_piece.max(piece.vertices.len());
                    max_indices_in_a_piece = max_indices_in_a_piece.max(piece.indices.len());
                }
                max_bind_count = max_bind_count.max(skin.skinning.binds.len());
            }
            Err(error) => match error.kind {
                SkinErrorKind::UnrecognizedMagic { got } if got == *b"Skin " => {
                    rejected_legacy_text_magic += 1;
                }
                _ => {
                    rejected_other.push(path.clone());
                    other_errors.push(format!("{}: {error}", path.display()));
                }
            },
        }
    }

    eprintln!(
        "skn2 corpus: {} files, {parsed_ok} parsed to exact EOF ({parsed_legacy} of them \
         legacy SKIN\\0), {rejected_legacy_text_magic} rejected (legacy text), {} rejected for \
         another reason; max_pieces={max_pieces} max_vertices_in_a_piece={max_vertices_in_a_piece} \
         max_indices_in_a_piece={max_indices_in_a_piece} max_bind_count={max_bind_count}",
        files.len(),
        rejected_other.len(),
    );
    assert!(
        rejected_other.is_empty(),
        "unexpected rejection reason(s), first few: {:?}",
        &other_errors[..other_errors.len().min(5)]
    );

    assert_eq!(
        parsed_ok, 612,
        "shipped files parsing (540 SKN2 + 72 legacy SKIN\\0)"
    );
    assert_eq!(parsed_legacy, 72, "shipped files with the SKIN\\0 magic");
    assert_eq!(
        rejected_legacy_text_magic, 2,
        "shipped files with the legacy 'Skin ' text magic"
    );
    assert_eq!(parsed_ok + rejected_legacy_text_magic, 614);

    // Corpus maxima the reader's resource limits are sized against (see the `MAX_*` constants'
    // doc comments in `src/model/skn2.rs`): recording them here means a limit that becomes too
    // tight for the real corpus fails this test, not a silent truncation somewhere else.
    assert_eq!(max_pieces, 18);
    assert_eq!(max_vertices_in_a_piece, 14_779);
    assert_eq!(max_indices_in_a_piece, 55_575);
    assert_eq!(max_bind_count, 15_761);
}

/// The format document's own control values for `bik14.SKIN`, measured independently here rather
/// than copied: a Python byte-follower over the real file confirmed every one of these numbers
/// before this reader existed, including the exact EOF position (`85_551` == the file's real size).
#[test]
fn bik14_skin_matches_the_documented_control_values() {
    let path = game_dir().join("Data_unpacked/datavz/Animations/Skins/Characters/bik14.SKIN");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: bik14.SKIN unavailable ({})", path.display());
        return;
    };
    assert_eq!(bytes.len(), 85_551);

    let skin = Skin::parse("bik14", &bytes).expect("bik14.SKIN is a valid SKN2 file");
    assert_eq!(skin.version, 0x8001);
    assert_eq!(skin.pieces.len(), 1);
    let piece = &skin.pieces[0];
    assert_eq!(piece.name, "bigratskinn_shad");
    assert_eq!(piece.vertices.len(), 820);
    assert_eq!(piece.indices.len(), 2610);
    assert_eq!(piece.indices.len() / 3, 870, "triangle count");
    assert_eq!(skin.skinning.bucket_counts, [688, 132, 0, 0, 0]);
    assert_eq!(skin.skinning.binds.len(), 820);
    assert_eq!(skin.bone_names().len(), 37);
}

/// The two shipped `Vehicles/chmo.SKIN` and `.../reactor_small.SKIN` legacy-text files, read
/// individually so a failure here points straight at one specific file rather than only showing up
/// as a changed count in the whole-corpus test.
#[test]
fn the_two_shipped_legacy_text_files_are_rejected_by_path() {
    let base = game_dir().join("Data_unpacked");
    let candidates = [
        base.join("datavz/Animations/Skins/Vehicles/chmo.SKIN"),
        base.join("kdr_animations/Animations/anims/items/reactor_small.SKIN"),
    ];
    let mut checked = 0usize;
    for path in candidates {
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skip: {} unavailable", path.display());
            continue;
        };
        checked += 1;
        let error = Skin::parse(&path.to_string_lossy(), &bytes)
            .expect_err("legacy-text-magic file must not parse as SKN2");
        match error.kind {
            SkinErrorKind::UnrecognizedMagic { got } => assert_eq!(&got, b"Skin "),
            other => panic!(
                "{}: expected UnrecognizedMagic, got {other:?}",
                path.display()
            ),
        }
    }
    if checked == 0 {
        eprintln!("skip: neither legacy-text .SKIN file is available");
    }
}

// ---------------------------------------------------------------------------------------------
// KDR-102: the legacy binary `"SKIN\0"` format (72 shipped files; 8 `item_model` drop skins +
// the `What_is` fallback among them). Layout pinned by `recon/annotations/kdgame-kdr102.jsonl`
// ([ДИЗ 0x456280/0x456190/0x456070], transcode [ПСК 0x454B60] + [ДИЗ 0x452450..0x452CD0]) and
// byte-validated by a follower over all 72 files to exact EOF before this was written.
//
// File: "SKIN\0" | payloadSize = size-9 | version 0x8001 | pieceCount, pieces byte-identical to
// SKN2, then recordCount × { bone name STRING, entryCount u32, entryCount × 28B entry }.
// Entry = { exporter-garbage u32 (never read by the original), offset f32[3], weight f32,
// piece u32, vertex u32 }.
// ---------------------------------------------------------------------------------------------

struct LegacyEntrySpec {
    /// The opaque first dword: heap pointers in the shipped files, never read by the original
    /// loader — pinned verbatim here to prove the reader does not need it.
    opaque: u32,
    offset: [f32; 3],
    weight: f32,
    piece: u32,
    vertex: u32,
}

fn push_legacy_entry(buffer: &mut Vec<u8>, entry: &LegacyEntrySpec) {
    push_u32(buffer, entry.opaque);
    for component in entry.offset {
        push_f32(buffer, component);
    }
    push_f32(buffer, entry.weight);
    push_u32(buffer, entry.piece);
    push_u32(buffer, entry.vertex);
}

struct LegacyRecordSpec {
    bone: &'static str,
    entries: Vec<LegacyEntrySpec>,
}

fn push_legacy_record(buffer: &mut Vec<u8>, record: &LegacyRecordSpec) {
    push_string(buffer, record.bone);
    push_u32(buffer, record.entries.len() as u32);
    for entry in &record.entries {
        push_legacy_entry(buffer, entry);
    }
}

fn build_legacy_skin(pieces: &[PieceSpec], records: &[LegacyRecordSpec]) -> Vec<u8> {
    let mut payload = Vec::new();
    push_u32(&mut payload, 0x8001); // version (sub_456280 gates on the same value)
    push_u32(&mut payload, pieces.len() as u32); // pieceCount
    for piece in pieces {
        push_piece(&mut payload, piece);
    }
    push_u32(&mut payload, records.len() as u32); // recordCount
    for record in records {
        push_legacy_record(&mut payload, record);
    }
    finalize_with_magic(b"SKIN\0", payload)
}

fn simple_vertex(position: [f32; 3]) -> VertexSpec {
    VertexSpec {
        position,
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
    }
}

/// KDR-102 red test: the shipped legacy binary magic must parse into the SAME [`Skin`] shape the
/// SKN2 reader produces (that is the whole point — every existing consumer keeps working), with
/// the skinning section transcoded: one influence per 28-byte entry, grouped per (piece, vertex)
/// into one bind, each influence's weight entry `[x, y, z, weight, 0.0]` (the fifth float is the
/// bit-exact zero the original's own transcode writes, [ДИЗ 0x452450]).
#[test]
fn parses_the_legacy_binary_magic_into_the_skin_shape() {
    let piece = PieceSpec {
        name: "money_shad",
        vertices: vec![
            simple_vertex([1.0, 2.0, 3.0]),
            simple_vertex([4.0, 5.0, 6.0]),
        ],
        indices: vec![0, 1, 0],
    };
    let bytes = build_legacy_skin(
        &[piece],
        &[LegacyRecordSpec {
            bone: "Bip01 R Hand",
            entries: vec![
                LegacyEntrySpec {
                    opaque: 0x073B_98B0,
                    offset: [0.5, 0.0, 0.25],
                    weight: 1.0,
                    piece: 0,
                    vertex: 0,
                },
                LegacyEntrySpec {
                    opaque: 0x073B_98BC,
                    offset: [0.75, 0.5, 0.0],
                    weight: 1.0,
                    piece: 0,
                    vertex: 1,
                },
            ],
        }],
    );
    assert_eq!(&bytes[..5], b"SKIN\0");

    let skin = Skin::parse("money", &bytes).expect("legacy SKIN\\0 must parse");
    assert_eq!(skin.version, 0x8001);
    assert_eq!(skin.pieces.len(), 1);
    assert_eq!(skin.pieces[0].name, "money_shad");
    assert_eq!(skin.pieces[0].vertices.len(), 2);
    assert_eq!(skin.pieces[0].indices, vec![0, 1, 0]);
    // Transcode: one bind per vertex, single bone slot, pad0 = piece, pad1 = vertex.
    assert_eq!(skin.skinning.bucket_counts, [2, 0, 0, 0, 0]);
    assert_eq!(skin.skinning.binds.len(), 2);
    assert_eq!(skin.skinning.binds[0].bone_slots[0], "Bip01 R Hand");
    assert_eq!(skin.skinning.binds[0].pad0, 0);
    assert_eq!(skin.skinning.binds[0].pad1, 0);
    assert_eq!(skin.skinning.binds[1].pad1, 1);
    assert_eq!(
        skin.skinning.weight_blocks[0]
            .iter()
            .map(|entry| entry.as_slice())
            .collect::<Vec<_>>(),
        vec![
            [0.5f32, 0.0, 0.25, 1.0, 0.0].as_slice(),
            [0.75, 0.5, 0.0, 1.0, 0.0].as_slice(),
        ],
        "each influence's five floats: offset xyz, weight, and the fifth float zero"
    );
}

/// The transcode groups entries ACROSS records onto one bind when they target the same vertex:
/// a vertex weighted between two bones has one entry in each bone's record ([ДАН] soldier.skin:
/// Σ весов каждой вершины = 1.0, у вершины до 5 влияний). Entries land in bind slots in file
/// order — what the original's bucket builders do too ([ДИЗ 0x452450..0x452CD0] walk the
/// records in file order and append to the first free slot).
#[test]
fn legacy_entries_from_different_records_group_onto_one_multi_influence_bind() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![simple_vertex([0.0; 3]), simple_vertex([1.0; 3])],
        indices: vec![],
    };
    let bytes = build_legacy_skin(
        &[piece],
        &[
            LegacyRecordSpec {
                bone: "Bip01 Spine",
                entries: vec![
                    LegacyEntrySpec {
                        opaque: 1,
                        offset: [0.1, 0.2, 0.3],
                        weight: 0.25,
                        piece: 0,
                        vertex: 0,
                    },
                    LegacyEntrySpec {
                        opaque: 2,
                        offset: [1.0, 0.0, 0.0],
                        weight: 1.0,
                        piece: 0,
                        vertex: 1,
                    },
                ],
            },
            LegacyRecordSpec {
                bone: "Bip01 Head",
                entries: vec![LegacyEntrySpec {
                    opaque: 3,
                    offset: [0.4, 0.5, 0.6],
                    weight: 0.75,
                    piece: 0,
                    vertex: 0,
                }],
            },
        ],
    );

    let skin = Skin::parse("test", &bytes).expect("legacy SKIN\\0 must parse");
    // Vertex 0 has two influences -> bucket 1; vertex 1 stays in bucket 0.
    assert_eq!(skin.skinning.bucket_counts, [1, 1, 0, 0, 0]);
    assert_eq!(skin.skinning.binds.len(), 2);
    let vertex0 = &skin.skinning.binds[0];
    assert_eq!(vertex0.bone_slots[0], "Bip01 Spine");
    assert_eq!(vertex0.bone_slots[1], "Bip01 Head");
    for slot in &vertex0.bone_slots[2..] {
        assert!(slot.is_empty(), "unused slots stay empty");
    }
    assert_eq!(skin.skinning.weight_blocks[1][0].len(), 10);
    assert_eq!(
        skin.skinning.weight_blocks[1][0][..4],
        [0.1, 0.2, 0.3, 0.25]
    );
    assert_eq!(
        skin.skinning.weight_blocks[1][0][5..9],
        [0.4, 0.5, 0.6, 0.75]
    );
    // blockB is the original transcode's per-bucket OFFSET table: exclusive prefix sums of the
    // bucket counts ([ПСК 0x454B60] writes the running totals next to bucketCounts).
    assert_eq!(skin.skinning.block_b, [0, 1, 2, 2, 2]);
}

/// A vertex with MORE than five influences gets no bind at all and renders at the origin — the
/// original has bucket builders only for k = 1..5 ([ДИЗ 0x452450..0x452CD0] each gate on
/// `count == k`), so its transcode leaves such a vertex unbound. Measured corpus degeneracy:
/// exactly one such vertex ships (businesswoman.SKIN piece 0 vertex 294, 7 influences).
#[test]
fn a_legacy_vertex_with_more_than_five_influences_is_left_unbound() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![simple_vertex([0.0; 3])],
        indices: vec![],
    };
    let entries: Vec<LegacyEntrySpec> = (0..6)
        .map(|vertex_batch| LegacyEntrySpec {
            opaque: vertex_batch,
            offset: [0.0, 1.0, 2.0],
            weight: 1.0 / 6.0,
            piece: 0,
            vertex: 0,
        })
        .collect();
    let bytes = build_legacy_skin(
        &[piece],
        &[LegacyRecordSpec {
            bone: "Bip01 Spine",
            entries,
        }],
    );

    let skin = Skin::parse("test", &bytes).expect("legacy SKIN\\0 must parse");
    assert!(
        skin.skinning.binds.is_empty(),
        "a 6-influence vertex must not produce a bind: the original has no bucket for it"
    );
    assert_eq!(skin.skinning.bucket_counts, [0, 0, 0, 0, 0]);
}

/// Mutation coverage for the legacy reader's bounds: an entry whose (piece, vertex) target does
/// not exist is a corrupt file. The original throws `std::out_of_range` here ([ДИЗ 0x452450]'s
/// `__stl_throw_out_of_range("vector")`); the port refuses the file with a distinguishable error.
#[test]
fn rejects_a_legacy_entry_targeting_a_vertex_that_does_not_exist() {
    let piece = PieceSpec {
        name: "mat",
        vertices: vec![simple_vertex([0.0; 3])],
        indices: vec![],
    };
    let bytes = build_legacy_skin(
        &[piece],
        &[LegacyRecordSpec {
            bone: "Bip01 R Hand",
            entries: vec![LegacyEntrySpec {
                opaque: 0,
                offset: [0.0, 0.0, 0.0],
                weight: 1.0,
                piece: 0,
                vertex: 9, // the piece has one vertex
            }],
        }],
    );
    let error = Skin::parse("test", &bytes).expect_err("out-of-range target must be rejected");
    match error.kind {
        SkinErrorKind::InfluenceTargetOutOfRange {
            piece,
            vertex,
            piece_count,
            vertex_count,
        } => {
            assert_eq!(piece, 0);
            assert_eq!(vertex, 9);
            assert_eq!(piece_count, 1);
            assert_eq!(vertex_count, 1);
        }
        other => panic!("expected InfluenceTargetOutOfRange, got {other:?}"),
    }
}

/// Truncation coverage for the legacy skinning section: cutting inside the record list must be a
/// `Truncated` error, never a panic (the same contract the SKN2 path pins, now for the record
/// loop's own fields).
#[test]
fn truncation_inside_the_legacy_skinning_section_is_an_error_not_a_panic() {
    let piece = one_vertex_piece("mat");
    let full = build_legacy_skin(
        &[piece],
        &[LegacyRecordSpec {
            bone: "Bip01 R Hand",
            entries: vec![LegacyEntrySpec {
                opaque: 0,
                offset: [0.0, 0.0, 0.0],
                weight: 1.0,
                piece: 0,
                vertex: 0,
            }],
        }],
    );
    // Cut points land one per field: inside the bone-name bytes, inside entryCount, mid-entry
    // (offset floats), and inside the entry's final vertex dword.
    for cut in [
        full.len() - 41,
        full.len() - 30,
        full.len() - 17,
        full.len() - 5,
    ] {
        let mut truncated = full[..cut].to_vec();
        let payload_len = (cut - 9) as u32;
        truncated[5..9].copy_from_slice(&u32_le(payload_len));
        let error = Skin::parse("test", &truncated).expect_err("truncated legacy must not parse");
        assert!(
            matches!(error.kind, SkinErrorKind::Truncated { .. }),
            "cut at {cut}: expected Truncated, got {:?}",
            error.kind
        );
    }
}

/// ⭐ KDR-102: the nine shipped legacy skins the scattered-item path actually loads — the 8
/// `item_model` skins of droppable items (`weapons.txt`..`equipment.txt` column resolved through
/// the kdr_animations>datavz overlay, exactly what `resolve_scattered_kind` reads) plus the
/// `What_is` fallback. Each must parse to exact EOF, build into a mesh, and carry REAL geometry
/// in its influences (rest positions are accumulated from influence offsets, so an all-zero
/// transcode would render every dropped item as a dot at its hex centre).
#[test]
fn the_shipped_legacy_item_drop_skins_parse_and_build() {
    use kdgame::model::skin_mesh::SkinMesh;

    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
    let assets = kdgame::shell::Assets::new(base);
    let drop_skins = [
        "animations/skins/items/equipment/money.skin",
        "animations/skins/items/equipment/case.skin",
        "animations/skins/items/equipment/moneycase.skin",
        "animations/skins/items/equipment/notebook.skin",
        "animations/skins/items/equipment/old_key.skin",
        "animations/skins/items/equipment/old_weapon.skin",
        "animations/skins/items/equipment/sapper_armor.skin",
        "animations/skins/items/shells/reactor_small.skin",
        "animations/skins/items/what_is.skin",
    ];
    for logical in drop_skins {
        let bytes = assets
            .asset_bytes(logical)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        assert_eq!(&bytes[..5], b"SKIN\0", "{logical}: expected legacy magic");
        let skin =
            Skin::parse(logical, &bytes).unwrap_or_else(|error| panic!("{logical}: {error}"));
        let mesh = SkinMesh::build(&skin)
            .unwrap_or_else(|error| panic!("{logical}: mesh build failed: {error}"));
        // Real geometry: the influence offsets must place vertices somewhere away from the
        // origin (money.SKIN, the smallest, spans centimetres around its bind pose).
        let mut deformed = kdgame::model::skin_mesh::DeformedMesh::for_mesh(&mesh);
        mesh.rest_positions(&mut deformed);
        let spread = mesh
            .pieces()
            .iter()
            .enumerate()
            .flat_map(|(piece, _)| deformed.piece(piece).iter())
            .fold(0.0f32, |max, position| {
                max.max(position.x.abs())
                    .max(position.y.abs())
                    .max(position.z.abs())
            });
        assert!(
            spread > 0.001,
            "{logical}: every rest position is at the origin -- the transcode lost the geometry"
        );
    }
}

/// Corpus pin for the legacy transcode, measured by a Python follower over all 72 shipped
/// `SKIN\0` files before the reader existed (recon/annotations/kdgame-kdr102.jsonl): 16 546
/// binds over 16 547 vertices — every vertex except the one 6-influence businesswoman vertex —
/// spread over buckets {1: 14 856, 2: 1 072, 3: 409, 4: 188, 5: 21} = 19 084 influences. Also
/// re-runs the SKN2 cross-checks in transcoded form: Σ bucketCounts == binds.len(), every
/// (pad0, pad1) unique and inside its piece, and `SkinMesh::build` green on every file.
#[test]
fn every_shipped_legacy_skin_transcodes_with_the_measured_bucket_totals() {
    let root = game_dir().join("Data_unpacked/kdr_animations/Animations/Skins");
    if !root.is_dir() {
        eprintln!("skip: KDR .SKIN corpus unavailable ({})", root.display());
        return;
    }
    use kdgame::model::skin_mesh::SkinMesh;
    use std::collections::BTreeSet;

    let mut files = Vec::new();
    find_skin_files(&root, &mut files);
    files.sort();

    let mut legacy_files = 0usize;
    let mut total_binds = 0usize;
    let mut bucket_totals = [0usize; 5];
    let mut parsed_skn2 = 0usize;
    for path in &files {
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let name = path.to_string_lossy();
        let skin = match Skin::parse(&name, &bytes) {
            Ok(skin) => skin,
            Err(error) if matches!(error.kind, SkinErrorKind::UnrecognizedMagic { got } if got == *b"Skin ") =>
            {
                continue;
            }
            Err(error) => panic!("{}: {error}", path.display()),
        };
        if &bytes[..5] == b"SKN2\0" {
            parsed_skn2 += 1;
            continue;
        }
        legacy_files += 1;
        total_binds += skin.skinning.binds.len();
        for (bucket, count) in skin.skinning.bucket_counts.iter().enumerate() {
            bucket_totals[bucket] += *count as usize;
        }
        // Transcoded cross-checks (the legacy format carries no counts of its own to lie about,
        // so these guard the transcode, not the file).
        let bucket_sum: u32 = skin.skinning.bucket_counts.iter().sum();
        assert_eq!(
            bucket_sum as usize,
            skin.skinning.binds.len(),
            "{name}: bucket counts must sum to the bind count"
        );
        let mut seen = BTreeSet::new();
        for bind in &skin.skinning.binds {
            let piece = bind.pad0 as usize;
            let piece_vertices = skin.pieces[piece].vertices.len();
            assert!(
                (bind.pad1 as usize) < piece_vertices,
                "{name}: bind targets vertex {} of {piece_vertices}-vertex piece {piece}",
                bind.pad1
            );
            assert!(
                seen.insert((bind.pad0, bind.pad1)),
                "{name}: two binds target the same vertex (piece {}, vertex {})",
                bind.pad0,
                bind.pad1
            );
        }
        SkinMesh::build(&skin).unwrap_or_else(|error| panic!("{name}: mesh build failed: {error}"));
    }

    assert_eq!(legacy_files, 72, "shipped SKIN\\0 files under Skins/");
    assert_eq!(parsed_skn2, 335, "shipped SKN2 files in the same tree");
    assert_eq!(
        total_binds, 16_546,
        "transcoded binds across the legacy corpus"
    );
    assert_eq!(
        bucket_totals,
        [14_856, 1_072, 409, 188, 21],
        "per-bucket influence totals across the legacy corpus"
    );
}
