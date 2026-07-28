use kdgame::level::document::{LevelDocument, LevelErrorKind};
use mll_core::io::ObinStream;
use storage::Repository;

#[derive(Clone)]
struct Entry {
    name: String,
    kind: u32,
    payload: Vec<u8>,
    children: Vec<Entry>,
}

fn entry(name: &str, kind: u32, payload: Vec<u8>, children: Vec<Entry>) -> Entry {
    Entry {
        name: name.into(),
        kind,
        payload,
        children,
    }
}

fn repository() -> Vec<u8> {
    let repo = Repository::new("MASCEV04");
    let mut writer = ObinStream::new();
    repo.store(&mut writer, |_| "");
    writer.into_bytes()
}

fn write_entry(writer: &mut ObinStream, node: &Entry) {
    writer.write_cstr(&node.name);
    writer.write_u32(node.kind);
    writer.write_u32(node.payload.len() as u32);
    writer.write_bytes(&node.payload);
    writer.write_u32(node.children.len() as u32);
    for child in &node.children {
        write_entry(writer, child);
    }
}

fn fixture_with_counts(
    mesh_children: Vec<Entry>,
    root_count: usize,
    general_count: usize,
    shared_count: usize,
) -> Vec<u8> {
    let mut shared_children = vec![entry("mesh", 1, vec![], mesh_children)];
    shared_children.extend(
        (0..shared_count.saturating_sub(1))
            .map(|index| entry(&format!("shared_meta_{index}"), 0, vec![], vec![])),
    );
    shared_children.truncate(shared_count);

    let mut general_children = vec![
        entry("shared", 1, vec![], shared_children),
        entry("basis", 0, vec![0xAB], vec![]),
        entry("floors", 1, vec![], vec![entry("0", 0, vec![0xCD], vec![])]),
        entry("lightmap", 0, vec![], vec![]),
        entry(
            "objects",
            1,
            vec![],
            vec![entry("meta", 0, vec![1, 2], vec![])],
        ),
        entry("effects", 0, vec![], vec![]),
    ];
    general_children.extend(
        (0..general_count.saturating_sub(6))
            .map(|index| entry(&format!("general_meta_{index}"), 0, vec![], vec![])),
    );
    general_children.truncate(general_count);

    let mut root_children = vec![
        entry("general", 1, vec![], general_children),
        entry(
            "transient",
            1,
            vec![],
            vec![entry(
                "floors",
                1,
                vec![],
                vec![entry(
                    "floor1",
                    1,
                    vec![],
                    vec![entry(
                        "basis",
                        1,
                        vec![],
                        vec![entry("mesh", 0, repository(), vec![])],
                    )],
                )],
            )],
        ),
    ];
    root_children.extend(
        (0..root_count.saturating_sub(2))
            .map(|index| entry(&format!("root_meta_{index}"), 0, vec![], vec![])),
    );
    root_children.truncate(root_count);

    let root = entry("root", 1, vec![], root_children);
    let mut writer = ObinStream::new();
    writer.write_u32(1);
    writer.write_u32(0);
    writer.write_u32(1);
    write_entry(&mut writer, &root);
    writer.into_bytes()
}

fn fixture(mesh_children: Vec<Entry>) -> Vec<u8> {
    fixture_with_counts(mesh_children, 2, 6, 1)
}

fn repository_header(class_count: u32, object_count: u32) -> ObinStream {
    let mut writer = ObinStream::new();
    writer.write_cstr("MASCEV04");
    writer.write_u32(0);
    writer.write_u32(2);
    writer.write_u32(class_count);
    if class_count == 1 {
        writer.write_cstr("[Vis.Node]");
    }
    writer.write_u32(object_count);
    writer
}

fn valid_fixture() -> Vec<u8> {
    fixture(vec![
        entry("0", 0, repository(), vec![]),
        entry("1", 0, repository(), vec![]),
    ])
}

/// A representative M2 archive: shared meshes are an asset repository, while rendered static
/// geometry is stored as one `MASCEV04` payload per `transient/floors/*/basis/mesh` path.
fn fixture_with_static_floor_basis() -> Vec<u8> {
    let shared = entry(
        "shared",
        1,
        vec![],
        vec![entry(
            "mesh",
            1,
            vec![],
            vec![entry("0", 0, repository(), vec![])],
        )],
    );
    let general = entry(
        "general",
        1,
        vec![],
        vec![
            shared,
            entry("conditions", 0, vec![], vec![]),
            entry("basis", 0, vec![], vec![]),
            entry("lightmap", 0, vec![], vec![]),
            entry("grass", 0, vec![], vec![]),
            entry("objects", 0, vec![], vec![]),
        ],
    );
    let transient = entry(
        "transient",
        1,
        vec![],
        vec![entry(
            "floors",
            1,
            vec![],
            vec![entry(
                "floor1",
                1,
                vec![],
                vec![entry(
                    "basis",
                    1,
                    vec![],
                    vec![entry("mesh", 0, repository(), vec![])],
                )],
            )],
        )],
    );
    let root = entry("root", 1, vec![], vec![general, transient]);
    let mut writer = ObinStream::new();
    writer.write_u32(1);
    writer.write_u32(0);
    writer.write_u32(1);
    write_entry(&mut writer, &root);
    writer.into_bytes()
}

fn placement_payload(
    properties: &[(&str, &str)],
    mesh_index: u32,
    world: [f32; 16],
    tail: usize,
) -> Vec<u8> {
    let mut writer = ObinStream::new();
    writer.write_u32(properties.len() as u32);
    for (key, value) in properties {
        writer.write_cstr(key);
        writer.write_cstr(value);
    }
    writer.write_u32(mesh_index);
    for value in world {
        writer.write_bytes(&value.to_le_bytes());
    }
    writer.write_bytes(&vec![0xA5; tail]);
    writer.into_bytes()
}

fn fixture_with_object(payload: Vec<u8>) -> Vec<u8> {
    let shared = entry(
        "shared",
        1,
        vec![],
        vec![entry(
            "mesh",
            1,
            vec![],
            vec![entry("0", 0, repository(), vec![])],
        )],
    );
    let general = entry(
        "general",
        1,
        vec![],
        vec![
            shared,
            entry("conditions", 0, vec![], vec![]),
            entry("basis", 0, vec![], vec![]),
            entry(
                "floors",
                1,
                vec![],
                vec![entry(
                    "floor1",
                    1,
                    vec![],
                    vec![entry(
                        "object",
                        1,
                        vec![],
                        vec![entry("StaticObj", 0, payload, vec![])],
                    )],
                )],
            ),
            entry("grass", 0, vec![], vec![]),
            entry("objects", 0, vec![], vec![]),
        ],
    );
    let transient = entry(
        "transient",
        1,
        vec![],
        vec![entry(
            "floors",
            1,
            vec![],
            vec![entry(
                "floor1",
                1,
                vec![],
                vec![entry(
                    "basis",
                    1,
                    vec![],
                    vec![entry("mesh", 0, repository(), vec![])],
                )],
            )],
        )],
    );
    let root = entry("root", 1, vec![], vec![general, transient]);
    let mut writer = ObinStream::new();
    writer.write_u32(1);
    writer.write_u32(0);
    writer.write_u32(1);
    write_entry(&mut writer, &root);
    writer.into_bytes()
}

fn identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

#[test]
fn parses_exact_static_object_placement_from_floor_object_path() {
    let mut world = identity();
    world[12..15].copy_from_slice(&[12.0, -3.0, 7.5]);
    let bytes = fixture_with_object(placement_payload(&[("class", "static")], 0, world, 44));

    let doc = LevelDocument::parse("placement", &bytes).expect("static placement");
    assert_eq!(doc.object_placements.len(), 1);
    let placement = &doc.object_placements[0];
    assert_eq!(
        placement.path,
        "root/general/floors/floor1/object/StaticObj"
    );
    assert_eq!(placement.shared_mesh_index, 0);
    assert_eq!(placement.world.0, world);
}

#[test]
fn preserves_long_tail_object_section_without_renderable_static_placement() {
    let bytes = fixture_with_object(placement_payload(&[], 0, identity(), 45));
    let doc = LevelDocument::parse("long-tail", &bytes).expect("known deferred payload");

    assert!(doc.object_placements.is_empty());
    assert!(doc
        .sections
        .iter()
        .any(|section| section.path == "root/general/floors/floor1/object/StaticObj"));
}

#[test]
fn skips_short_static_object_remainder_after_valid_properties() {
    // A leaf whose trailing bytes are fewer than one index+matrix record is not a placement we
    // recognise; it is consumed as an inert section so the level still loads (symmetric with the
    // long-tail case) rather than aborting the whole load.
    let bytes = fixture_with_object(placement_payload(&[], 0, identity(), 43));
    let doc = LevelDocument::parse("short-tail", &bytes).expect("short remainder is skipped");

    assert!(doc.object_placements.is_empty());
    assert!(doc
        .sections
        .iter()
        .any(|section| section.path == "root/general/floors/floor1/object/StaticObj"));
}

#[test]
fn rejects_malformed_nonfinite_and_oob_static_object_placements_with_context() {
    let malformed = fixture_with_object(vec![1, 0, 0, 0, b'k']);
    let error = LevelDocument::parse("malformed", &malformed).expect_err("truncated property");
    assert_eq!(error.section, "root/general/floors/floor1/object/StaticObj");
    assert!(matches!(error.kind, LevelErrorKind::Truncated { .. }));

    let mut nonfinite = identity();
    nonfinite[0] = f32::NAN;
    let error = LevelDocument::parse(
        "nonfinite",
        &fixture_with_object(placement_payload(&[], 0, nonfinite, 44)),
    )
    .expect_err("non-finite transform");
    assert!(matches!(
        error.kind,
        LevelErrorKind::NonFiniteObjectTransform
    ));

    let error = LevelDocument::parse(
        "oob",
        &fixture_with_object(placement_payload(&[], 1, identity(), 44)),
    )
    .expect_err("shared mesh index outside repository");
    assert!(matches!(
        error.kind,
        LevelErrorKind::ObjectMeshIndexOutOfBounds {
            index: 1,
            available: 1
        }
    ));
}

#[test]
fn parses_complete_archive_with_meshes_and_deferred_sections() {
    let bytes = valid_fixture();
    let doc = LevelDocument::parse("fixture", &bytes).expect("valid fixture");
    assert_eq!(doc.shared_meshes.len(), 2);
    assert_eq!(doc.static_meshes.len(), 1);
    assert!(doc.sections.iter().any(|s| s.path.ends_with("/floors")));
    assert!(doc.sections.iter().any(|s| s.path.ends_with("/objects")));
    assert_eq!(doc.consumed, bytes.len());
}

#[test]
fn separates_shared_asset_repositories_from_transient_floor_basis_geometry() {
    let doc = LevelDocument::parse("fixture", &fixture_with_static_floor_basis())
        .expect("valid static floor basis fixture");

    assert_eq!(doc.shared_meshes.len(), 1);
    assert_eq!(doc.static_meshes.len(), 1);
    assert!(doc
        .sections
        .iter()
        .any(|section| section.path == "root/transient/floors/floor1/basis/mesh"));
}

#[test]
fn rejects_wrong_archive_version_with_context() {
    let mut bytes = valid_fixture();
    bytes[..4].copy_from_slice(&2u32.to_le_bytes());
    let error = LevelDocument::parse("fixture", &bytes).expect_err("wrong version");
    assert_eq!(error.level, "fixture");
    assert_eq!(error.section, "root");
    assert_eq!(error.offset, 0);
    assert!(matches!(
        error.kind,
        LevelErrorKind::UnsupportedVersion { .. }
    ));
}

#[test]
fn rejects_wrong_canonical_name_count_and_mesh_child_contracts() {
    for (needle, expected) in [
        (b"root\0".as_slice(), "root"),
        (b"general\0".as_slice(), "general"),
        (b"mesh\0".as_slice(), "mesh"),
    ] {
        let mut bytes = valid_fixture();
        let offset = bytes
            .windows(needle.len())
            .position(|window| window == needle)
            .expect("name");
        bytes[offset] = b'x';
        let error = LevelDocument::parse("fixture", &bytes).expect_err(expected);
        assert_eq!(error.level, "fixture");
        assert!(matches!(error.kind, LevelErrorKind::BadName { .. }));
    }

    let bytes = fixture(vec![entry("2", 0, repository(), vec![])]);
    let error = LevelDocument::parse("fixture", &bytes).expect_err("sequential child index");
    assert!(matches!(error.kind, LevelErrorKind::BadName { .. }));

    let bytes = fixture(vec![entry("0", 1, repository(), vec![])]);
    let error = LevelDocument::parse("fixture", &bytes).expect_err("mesh child kind");
    assert!(matches!(error.kind, LevelErrorKind::BadKind { .. }));

    let bytes = fixture(vec![entry(
        "0",
        0,
        repository(),
        vec![entry("nested", 0, vec![], vec![])],
    )]);
    let error = LevelDocument::parse("fixture", &bytes).expect_err("mesh child count");
    assert!(matches!(error.kind, LevelErrorKind::BadCount { .. }));
}

#[test]
fn rejects_truncated_payload_and_declared_payload_size_mismatch() {
    let mut truncated = valid_fixture();
    truncated.truncate(truncated.len() - 1);
    let error = LevelDocument::parse("fixture", &truncated).expect_err("truncated archive");
    assert!(matches!(error.kind, LevelErrorKind::Truncated { .. }));

    let mut mismatch = fixture(vec![entry("0", 0, repository(), vec![])]);
    let tag = b"MASCEV04\0";
    let start = mismatch
        .windows(tag.len())
        .position(|window| window == tag)
        .expect("repo tag");
    let payload_size_offset = start - 4;
    let old = u32::from_le_bytes(
        mismatch[payload_size_offset..start]
            .try_into()
            .expect("four bytes"),
    );
    mismatch[payload_size_offset..start].copy_from_slice(&(old + 1).to_le_bytes());
    let error = LevelDocument::parse("fixture", &mismatch)
        .expect_err("payload must end at repository boundary");
    assert!(matches!(
        error.kind,
        LevelErrorKind::BadCount { .. }
            | LevelErrorKind::StorageBlockMismatch { .. }
            | LevelErrorKind::StorageRestore(_)
            | LevelErrorKind::Truncated { .. }
            | LevelErrorKind::ResourceLimit { .. }
    ));
}

#[test]
fn rejects_trailing_bytes() {
    let mut bytes = valid_fixture();
    bytes.extend_from_slice(b"extra");
    let error = LevelDocument::parse("fixture", &bytes).expect_err("trailing bytes");
    assert_eq!(error.offset, bytes.len() - 5);
    assert!(matches!(error.kind, LevelErrorKind::TrailingBytes { .. }));
}

#[test]
fn rejects_wrong_fixed_canonical_child_counts_with_context() {
    for (root_count, general_count, shared_count, section) in [
        (1, 6, 1, "root"),
        (3, 6, 1, "root"),
        (2, 5, 1, "root/general"),
        (2, 7, 1, "root/general"),
        (2, 6, 0, "root/general/shared"),
        (2, 6, 2, "root/general/shared"),
    ] {
        let bytes = fixture_with_counts(
            vec![entry("0", 0, repository(), vec![])],
            root_count,
            general_count,
            shared_count,
        );
        let error = LevelDocument::parse("fixture", &bytes).expect_err("fixed count mismatch");
        assert_eq!(error.level, "fixture");
        assert_eq!(error.section, section);
        assert!(matches!(error.kind, LevelErrorKind::BadCount { .. }));
    }
}

#[test]
fn rejects_hostile_repository_framing_without_panicking() {
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();

    let classes = repository_header(u32::MAX, 0);
    cases.push(("class count", classes.into_bytes()));

    let objects = repository_header(0, u32::MAX);
    cases.push(("object count", objects.into_bytes()));

    let mut bad_index = repository_header(1, 1);
    bad_index.write_u32(1);
    bad_index.write_u32(1);
    cases.push(("RLE index", bad_index.into_bytes()));

    let mut zero_run = repository_header(1, 1);
    zero_run.write_u32(0);
    zero_run.write_u32(0);
    cases.push(("zero RLE run", zero_run.into_bytes()));

    let mut overshoot = repository_header(1, 1);
    overshoot.write_u32(0);
    overshoot.write_u32(2);
    cases.push(("RLE overshoot", overshoot.into_bytes()));

    let mut truncated_blob = repository_header(1, 1);
    truncated_blob.write_u32(0);
    truncated_blob.write_u32(1);
    truncated_blob.write_u32(8);
    truncated_blob.write_bytes(&[1, 2]);
    cases.push(("truncated blob", truncated_blob.into_bytes()));

    let mut huge_blob = repository_header(1, 1);
    huge_blob.write_u32(0);
    huge_blob.write_u32(1);
    huge_blob.write_u32(u32::MAX);
    cases.push(("huge blob", huge_blob.into_bytes()));

    for (case, payload) in cases {
        let bytes = fixture(vec![entry("0", 0, payload, vec![])]);
        let result = std::panic::catch_unwind(|| LevelDocument::parse("fixture", &bytes));
        let error = result
            .expect("hostile repository must not panic")
            .expect_err(case);
        assert_eq!(error.level, "fixture");
        assert!(matches!(error.kind, LevelErrorKind::StorageRestore(_)));
    }
}

#[test]
fn accepts_non_utf8_deferred_section_names() {
    let mut bytes = valid_fixture();
    let name = b"objects\0";
    let offset = bytes
        .windows(name.len())
        .position(|window| window == name)
        .expect("deferred section");
    bytes[offset] = 0xFF;
    let doc =
        LevelDocument::parse("fixture", &bytes).expect("non-UTF8 deferred name is structural");
    assert_eq!(doc.consumed, bytes.len());
    assert!(doc
        .sections
        .iter()
        .any(|section| section.path.contains('\u{FFFD}')));
}

#[test]
fn restores_a_typed_storage_mesh_through_the_outer_document() {
    use storage::registry::Registry;
    use storage::slot::Ref;
    use storage::Repository;
    use vis::algebra::{Matrix3, Point3, Quaternion, Vector3};
    use vis::channel::{Channel, ChannelBase, ChannelData};
    use vis::node::Node;
    use vis::optionset::OptionSet;
    use vis::piece::PieceBody;
    use vis::shape::Shape;

    let identity = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    let mut registry = Registry::new();
    vis::register_all(&mut registry);
    let class = |name| registry.class_by_name(name).expect("registered class");
    let mut repo = Repository::new("MASCEV04");
    repo.add_object(Box::new(Node {
        class: class("[Vis.Node]"),
        name: "root".into(),
        parent_ref: Ref::NULL,
        options: OptionSet::new(),
        pre_rotate: identity,
        pre_translate: identity,
        rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
        translation: Vector3([0.0, 0.0, 0.0]),
        post_transform: identity,
    }));
    repo.add_object(Box::new(Shape {
        class: class("[Vis.Shape]"),
        body: PieceBody {
            name: "triangle".into(),
            node_ref: Ref(0),
            material_ref: Ref::NULL,
            options: OptionSet::new(),
        },
    }));
    repo.add_object(Box::new(Channel {
        class: class("[Vis.Channel<Position3>]"),
        base: ChannelBase {
            name: "position".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Position3(vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ]),
    }));
    repo.add_object(Box::new(Channel {
        class: class("[Vis.Channel<Index16>]"),
        base: ChannelBase {
            name: "index".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Index16(vec![0, 1, 2]),
    }));
    let mut writer = ObinStream::new();
    repo.store(&mut writer, |id| registry.info(id).name.as_str());
    let bytes = fixture(vec![entry("0", 0, writer.into_bytes(), vec![])]);
    let doc = LevelDocument::parse("typed", &bytes).expect("typed mesh document");
    assert_eq!(doc.shared_meshes.len(), 1);
    assert_eq!(doc.shared_meshes[0].raw_pieces.len(), 1);
    assert_eq!(doc.shared_meshes[0].raw_pieces[0].vertices.len(), 3);
    assert_eq!(doc.shared_meshes[0].raw_pieces[0].indices, vec![0, 1, 2]);
}

#[test]
fn preserves_distinct_raw_non_utf8_section_names() {
    let mut bytes = valid_fixture();
    let first = bytes
        .windows(b"objects\0".len())
        .position(|w| w == b"objects\0")
        .unwrap();
    bytes[first] = 0xFF;
    let second = bytes
        .windows(b"effects\0".len())
        .position(|w| w == b"effects\0")
        .unwrap();
    bytes[second] = 0xFE;
    let doc = LevelDocument::parse("fixture", &bytes).expect("raw deferred names");
    let invalid: Vec<_> = doc
        .sections
        .iter()
        .filter(|s| s.name_bytes.first() == Some(&0xFF) || s.name_bytes.first() == Some(&0xFE))
        .collect();
    assert_eq!(invalid.len(), 2);
    assert_ne!(invalid[0].name_bytes, invalid[1].name_bytes);
}

#[test]
fn rejects_declared_child_expansion_over_document_budget_without_panicking() {
    let mut bytes = valid_fixture();
    let metadata = bytes
        .windows(b"effects\0".len())
        .position(|w| w == b"effects\0")
        .unwrap();
    let count = metadata + b"effects\0".len() + 8;
    bytes[count..count + 4].copy_from_slice(&9_999u32.to_le_bytes());
    let result = std::panic::catch_unwind(|| LevelDocument::parse("fixture", &bytes));
    let error = result
        .expect("budget must not panic")
        .expect_err("expansion limit");
    assert_eq!(error.section, "root/general/effects");
    assert!(matches!(error.kind, LevelErrorKind::ResourceLimit { .. }));
}

#[test]
fn rejects_oversized_unterminated_outer_name_without_scanning_whole_document() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend(std::iter::repeat_n(b'x', 5_000));
    let error = LevelDocument::parse("fixture", &bytes).expect_err("oversized name");
    assert_eq!(error.offset, 12);
    assert!(matches!(error.kind, LevelErrorKind::ResourceLimit { .. }));
}

#[test]
fn rejects_mesh_child_count_before_attempting_storage_restore() {
    let bytes = fixture(vec![entry(
        "0",
        0,
        vec![0xFF],
        vec![entry("nested", 0, vec![], vec![])],
    )]);
    let error = LevelDocument::parse("fixture", &bytes).expect_err("mesh child count");
    assert!(matches!(
        error.kind,
        LevelErrorKind::BadCount {
            expected: 0,
            got: 1
        }
    ));
}
