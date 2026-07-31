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
    let mut buffer = Vec::new();
    buffer.extend_from_slice(b"SKN2\0");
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

/// The `"SKIN\0"` magic this port's full-tree sweep found (72 shipped files, all under
/// `kdr_animations/Animations/Skins/**`) is a THIRD variant the format document never examined
/// (its 203-file scope was `datavz/**/Skins/` only). Its piece section is byte-identical to `SKN2`
/// but its skinning section is not (confirmed by probe, see the module doc) -- so parsing it as
/// `SKN2` would silently produce wrong data for the tail of the file rather than failing loudly.
/// This pins that the reader refuses it outright instead.
#[test]
fn rejects_the_skin_binary_magic_as_a_distinct_outcome_too() {
    // A structurally SKN2-shaped payload (piece "mat", 1 vertex, no indices) stamped with the
    // "SKIN\0" tag instead of "SKN2\0" -- exactly the shape a naive 4-byte-only magic check would
    // wrongly accept.
    let piece = one_vertex_piece("mat");
    let skn2 = build_valid_skin(&[piece], "Bip01 Head");
    let mut bytes = skn2;
    bytes[0..5].copy_from_slice(b"SKIN\0");
    let error = Skin::parse("test", &bytes).expect_err("SKIN\\0 magic must not parse as SKN2");
    match error.kind {
        SkinErrorKind::UnrecognizedMagic { got } => assert_eq!(&got, b"SKIN\0"),
        other => panic!("expected UnrecognizedMagic, got {other:?}"),
    }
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
/// `datavz/**/Skins/` subset the format document scoped its own validation to), read to exact EOF or
/// rejected as a distinguishable non-`SKN2` magic.
///
/// Numbers below are measured, not copied from the format document: a Python byte-follower mirroring
/// this exact algorithm was run over the real corpus before this reader was written, to know what to
/// expect. They diverge from the document's own count in two ways worth calling out explicitly:
/// the full tree holds 614 files (not the document's 203-file scope), and it contains a THIRD magic,
/// `"SKIN\0"` (72 files, all under the separate `kdr_animations/Animations/Skins/**` tree the
/// document never examined), on top of the document's one known `"Skin "`-magic file -- except the
/// real corpus has TWO such files, not one (`Vehicles/chmo.SKIN` and
/// `kdr_animations/Animations/anims/items/reactor_small.SKIN`).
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
    let mut rejected_skin_magic = 0usize; // "SKIN\0"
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
                max_pieces = max_pieces.max(skin.pieces.len());
                for piece in &skin.pieces {
                    max_vertices_in_a_piece = max_vertices_in_a_piece.max(piece.vertices.len());
                    max_indices_in_a_piece = max_indices_in_a_piece.max(piece.indices.len());
                }
                max_bind_count = max_bind_count.max(skin.skinning.binds.len());
            }
            Err(error) => match error.kind {
                SkinErrorKind::UnrecognizedMagic { got } if got == *b"SKIN\0" => {
                    rejected_skin_magic += 1;
                }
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
        "skn2 corpus: {} files, {parsed_ok} parsed to exact EOF, {rejected_skin_magic} rejected \
         (SKIN\\0), {rejected_legacy_text_magic} rejected (legacy text), {} rejected for another \
         reason; max_pieces={max_pieces} max_vertices_in_a_piece={max_vertices_in_a_piece} \
         max_indices_in_a_piece={max_indices_in_a_piece} max_bind_count={max_bind_count}",
        files.len(),
        rejected_other.len(),
    );
    assert!(
        rejected_other.is_empty(),
        "unexpected rejection reason(s), first few: {:?}",
        &other_errors[..other_errors.len().min(5)]
    );

    assert_eq!(parsed_ok, 540, "shipped files parsing as pinned SKN2");
    assert_eq!(
        rejected_skin_magic, 72,
        "shipped files with the SKIN\\0 magic"
    );
    assert_eq!(
        rejected_legacy_text_magic, 2,
        "shipped files with the legacy 'Skin ' text magic"
    );
    assert_eq!(
        parsed_ok + rejected_skin_magic + rejected_legacy_text_magic,
        614
    );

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
