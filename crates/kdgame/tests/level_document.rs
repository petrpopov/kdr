use kdgame::level::document::{EffectPlacement, LevelDocument, LevelErrorKind, SoundPlacement};
use mll_core::io::ObinStream;
use storage::Repository;
use vis::algebra::Matrix3;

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
    // ⭐ KDR-90: сразу за матрицей в записи лежит инлайновая `KeyAnimation` ([ДАН],
    // прибавка в docs/audit/recon-door-animation.md); минимальный хвост (44 байта) -- это
    // она пустая (по одному нулевому ключу на дорожку). `tail` -- байты хвоста ВМЕСТЕ с ней;
    // недостающее до 44 -- обрезанная анимация, лишнее -- наполнитель.
    let anim = [
        1u8, 0, 0, 0, // nTrans = 1
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // TransKey { t = 0.0, pos = 0 }
        1, 0, 0, 0, // nAngles = 1
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, // AngleKey { t = 0.0, quat }
    ];
    let take = tail.min(anim.len());
    writer.write_bytes(&anim[..take]);
    if tail > anim.len() {
        writer.write_bytes(&vec![0xA5; tail - anim.len()]);
    }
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

/// A placement whose trailing record is LONGER than the minimum still instances: the mesh index
/// and world matrix sit in the same prefix, and whatever follows is runtime behavior this port
/// does not model. This test previously asserted the opposite -- that a longer tail yields no
/// placement at all -- which is what silently discarded 464 of the corpus's 3420 placements
/// (13.6%), among them the lamp halos and interior lights. See `ObjectPlacement`'s doc comment for
/// the corpus evidence that the prefix really is shared.
#[test]
fn a_longer_trailing_record_still_yields_a_placement_from_its_static_prefix() {
    let mut world = identity();
    world[12..15].copy_from_slice(&[4.0, 5.0, 6.0]);
    // 1664 extra bytes past the minimum: the shipped corpus's most common rejected size was a
    // 1732-byte remainder, i.e. exactly this shape.
    let bytes = fixture_with_object(placement_payload(&[], 0, world, 44 + 1620));
    let doc = LevelDocument::parse("long-tail", &bytes).expect("known deferred payload");

    assert_eq!(doc.object_placements.len(), 1);
    assert_eq!(doc.object_placements[0].world.0, world);
    assert!(doc.deferred_object_placements.is_empty());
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

/// То же, что `fixture_with_basis`, но корень несёт ТОЛЬКО `general` и заголовок версии
/// подставляется. Это форма всех 12 стоковых карт ВЗ:ПИ 1.1: у каждой корень = `[general]`
/// без `root/transient` (probe `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`:
/// 12/12 карт 1.1 без transient против 5/5 карт 1.0 с ним; статика запечена в
/// `general/basis`).
fn fixture_basis_without_transient(major: u32, minor: u32, payload: Vec<u8>) -> Vec<u8> {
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
            entry("floors", 1, vec![], vec![]),
            entry("basis", 1, vec![], vec![entry("dat", 0, payload, vec![])]),
            entry("lightmap", 1, vec![], vec![]),
        ],
    );
    let root = entry("root", 1, vec![], vec![general]);
    let mut writer = ObinStream::new();
    writer.write_u32(major);
    writer.write_u32(minor);
    writer.write_u32(1);
    write_entry(&mut writer, &root);
    writer.into_bytes()
}

/// Волна 2 (сток ВЗ): формат 1.1 обязан читаться — framing идентичен 1.0, отличается
/// только отсутствием `root/transient`, и потому требование этой секции версионное.
#[test]
fn accepts_the_vz_format_1_1_without_root_transient() {
    let bytes = fixture_basis_without_transient(1, 1, basis_triangle().build());
    let doc = LevelDocument::parse("fixture", &bytes).expect("1.1 document parses");
    assert_eq!(doc.consumed, bytes.len());
    assert!(
        doc.static_meshes.is_empty(),
        "1.1 не несёт transient-хранилищ статической геометрии"
    );
    let basis = doc.basis.expect("general/basis/dat декодирован");
    assert_eq!(basis.vertices.len(), 3);
}

/// Строгость для 1.0 не ослабляется: канон корня формата 1.0 требует `[general, transient]`
/// (5 из 5 стоковых карт), поэтому те же байты без transient 1.0 структурированно отвергает.
#[test]
fn version_1_0_still_requires_root_transient() {
    let bytes = fixture_basis_without_transient(1, 0, basis_triangle().build());
    let error = LevelDocument::parse("fixture", &bytes).expect_err("1.0 needs transient");
    // Отказ приходит на корне: сначала канон числа детей (2), у настоящих карт с вырезанным
    // transient дальше словила бы BadName/BadPath. Важен структурированный отказ с секцией root.
    assert_eq!(error.section, "root");
    assert!(matches!(
        error.kind,
        LevelErrorKind::BadCount { .. }
            | LevelErrorKind::BadName { .. }
            | LevelErrorKind::BadPath { .. }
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

// --- root/general/basis/dat: the 44-byte 2-UV level render geometry (M2.1) ---
//
// Layout per crates/kdgame/recon/LEVEL-FORMAT.md, decompiled from sub_418890 + sub_40EF70 +
// sub_418330 + sub_4182C0 + sub_419C30 and corpus-verified on all 32 shipped maps. The on-disk
// face stride is 20 bytes, not 24: sub_4182C0 reads 5 dwords and sets the sixth in-memory dword
// to -1.

struct BasisBuilder {
    version: Option<(u32, u32)>,
    names: Vec<String>,
    faces: Vec<[u32; 5]>,
    vertices: Vec<[f32; 11]>,
    declared_face_count: Option<u32>,
    declared_vertex_count: Option<u32>,
    declared_name_count: Option<u32>,
    trailer: Vec<u8>,
    truncate_to: Option<usize>,
}

impl BasisBuilder {
    fn new() -> Self {
        Self {
            version: None,
            names: Vec::new(),
            faces: Vec::new(),
            vertices: Vec::new(),
            declared_face_count: None,
            declared_vertex_count: None,
            declared_name_count: None,
            trailer: Vec::new(),
            truncate_to: None,
        }
    }
    fn name(mut self, name: &str) -> Self {
        self.names.push(name.into());
        self
    }
    /// `i0,i1,i2`, then the floor index at +12 (M2.4; real range `{1, 2}`) and the name-table
    /// index at +16.
    fn face(mut self, indices: [u32; 3], flags: u32, material: u32) -> Self {
        self.faces
            .push([indices[0], indices[1], indices[2], flags, material]);
        self
    }
    /// position(3), normal(3), color-as-f32-bits(1), uv(2), lightmap_uv(2).
    fn vertex(
        mut self,
        position: [f32; 3],
        normal: [f32; 3],
        color: u32,
        uv: [f32; 2],
        lightmap_uv: [f32; 2],
    ) -> Self {
        self.vertices.push([
            position[0],
            position[1],
            position[2],
            normal[0],
            normal[1],
            normal[2],
            f32::from_bits(color),
            uv[0],
            uv[1],
            lightmap_uv[0],
            lightmap_uv[1],
        ]);
        self
    }
    fn build(self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let name_count = self.declared_name_count.unwrap_or(self.names.len() as u32);
        match self.version {
            Some((major, minor)) => {
                out.extend_from_slice(&(-1i32).to_le_bytes());
                out.extend_from_slice(&major.to_le_bytes());
                out.extend_from_slice(&minor.to_le_bytes());
                out.extend_from_slice(&name_count.to_le_bytes());
            }
            None => out.extend_from_slice(&name_count.to_le_bytes()),
        }
        for name in &self.names {
            out.extend_from_slice(name.as_bytes());
            out.push(0);
        }
        let face_count = self.declared_face_count.unwrap_or(self.faces.len() as u32);
        out.extend_from_slice(&face_count.to_le_bytes());
        for face in &self.faces {
            for word in face {
                out.extend_from_slice(&word.to_le_bytes());
            }
        }
        let vertex_count = self
            .declared_vertex_count
            .unwrap_or(self.vertices.len() as u32);
        out.extend_from_slice(&vertex_count.to_le_bytes());
        for vertex in &self.vertices {
            for value in vertex {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out.extend_from_slice(&self.trailer);
        if let Some(limit) = self.truncate_to {
            out.truncate(limit);
        }
        out
    }
}

/// A minimal but structurally complete triangle: two materials, one face, three vertices whose
/// base UVs tile outside [0,1] while their lightmap UVs stay inside it (the corpus signature).
fn basis_triangle() -> BasisBuilder {
    BasisBuilder::new()
        .name("cwallshad")
        .name("cfloorshad")
        .face([0, 1, 2], 1, 1)
        .vertex(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0x0224_0108,
            [4.0, -2.0],
            [0.25, 0.75],
        )
        .vertex(
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            0x0224_0109,
            [8.0, -2.0],
            [0.5, 0.75],
        )
        .vertex(
            [2.0, 3.0, -1.0],
            [0.0, 0.0, 1.0],
            0x0224_010A,
            [8.0, 6.0],
            [0.5, 0.125],
        )
}

/// The archive shape the shipped maps actually use: `general/basis` is a container whose single
/// `dat` child holds the payload.
fn fixture_with_basis(payload: Vec<u8>) -> Vec<u8> {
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
    // Mirrors the shipped layout: `general` declares six children and `basis` is a container whose
    // single `dat` child holds the payload.
    let general = entry(
        "general",
        1,
        vec![],
        vec![
            shared,
            entry("floors", 1, vec![], vec![]),
            entry("Global Conditions", 0, vec![], vec![]),
            entry("basis", 1, vec![], vec![entry("dat", 0, payload, vec![])]),
            entry("lightmap", 1, vec![], vec![]),
            entry("grass_seeds", 0, vec![], vec![]),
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

fn parse_basis(payload: Vec<u8>) -> kdgame::level::basis::BasisGeometry {
    let bytes = fixture_with_basis(payload);
    let document = LevelDocument::parse("fixture", &bytes).expect("document parses");
    assert_eq!(
        document.consumed,
        bytes.len(),
        "the basis reader must not disturb outer archive framing"
    );
    document.basis.expect("root/general/basis/dat decodes")
}

fn basis_error(payload: Vec<u8>) -> LevelErrorKind {
    LevelDocument::parse("fixture", &fixture_with_basis(payload))
        .expect_err("malformed basis payload must be a structured error")
        .kind
}

#[test]
fn basis_decodes_names_faces_and_both_uv_sets() {
    let basis = parse_basis(basis_triangle().build());

    assert_eq!(basis.version, (0, 0));
    assert_eq!(basis.names, vec!["cwallshad", "cfloorshad"]);

    assert_eq!(basis.faces.len(), 1);
    assert_eq!(basis.faces[0].indices, [0, 1, 2]);
    assert_eq!(basis.faces[0].flags, 1);
    assert_eq!(basis.faces[0].material, 1);

    assert_eq!(basis.vertices.len(), 3);
    assert_eq!(basis.vertices[0].position, [0.0, 0.0, 0.0]);
    assert_eq!(basis.vertices[2].position, [2.0, 3.0, -1.0]);
    assert_eq!(basis.vertices[0].normal, [0.0, 0.0, 1.0]);
    assert_eq!(basis.vertices[1].color, 0x0224_0109);

    // The whole point of the milestone: the two UV sets stay distinct.
    assert_eq!(basis.vertices[0].uv, [4.0, -2.0]);
    assert_eq!(basis.vertices[0].lightmap_uv, [0.25, 0.75]);
    assert_eq!(basis.vertices[2].uv, [8.0, 6.0]);
    assert_eq!(basis.vertices[2].lightmap_uv, [0.5, 0.125]);
}

#[test]
fn basis_resolves_each_face_material_to_a_name() {
    let basis = parse_basis(basis_triangle().build());
    assert_eq!(basis.material_name(&basis.faces[0]), Some("cfloorshad"));
}

#[test]
fn basis_derives_bounds_by_expanding_over_face_vertices() {
    // sub_418890 walks every face's three vertices through the sub_40CBF0 AABB-expand when the
    // major version is <= 1, which is every shipped map.
    let basis = parse_basis(basis_triangle().build());
    assert_eq!(basis.bounds_min, [0.0, 0.0, -1.0]);
    assert_eq!(basis.bounds_max, [2.0, 3.0, 0.0]);
}

#[test]
fn basis_ignores_vertices_no_face_references_when_deriving_bounds() {
    // The AABB-expand is driven by the face table, not the vertex table.
    let payload = basis_triangle()
        .vertex(
            [1000.0, -1000.0, 500.0],
            [0.0, 0.0, 1.0],
            0,
            [0.0, 0.0],
            [0.0, 0.0],
        )
        .build();
    let basis = parse_basis(payload);
    assert_eq!(basis.vertices.len(), 4);
    assert_eq!(basis.bounds_min, [0.0, 0.0, -1.0]);
    assert_eq!(basis.bounds_max, [2.0, 3.0, 0.0]);
}

#[test]
fn basis_accepts_the_explicit_minus_one_version_header() {
    let mut builder = basis_triangle();
    builder.version = Some((1, 2));
    let basis = parse_basis(builder.build());
    assert_eq!(basis.version, (1, 2));
    assert_eq!(basis.names, vec!["cwallshad", "cfloorshad"]);
    assert_eq!(basis.vertices.len(), 3);
}

#[test]
fn basis_records_the_unparsed_octree_trailer_length() {
    let mut builder = basis_triangle();
    builder.trailer = vec![0xAB; 37];
    let basis = parse_basis(builder.build());
    assert_eq!(basis.trailer_bytes, 37);
}

#[test]
fn basis_face_index_outside_the_vertex_table_is_an_error() {
    // sub_418890 throws out_of_range on exactly this; we return a structured error instead.
    let payload = BasisBuilder::new()
        .name("m")
        .face([0, 1, 9], 0, 0)
        .vertex([0.0; 3], [0.0; 3], 0, [0.0; 2], [0.0; 2])
        .vertex([1.0; 3], [0.0; 3], 0, [0.0; 2], [0.0; 2])
        .vertex([2.0; 3], [0.0; 3], 0, [0.0; 2], [0.0; 2])
        .build();
    assert!(matches!(
        basis_error(payload),
        LevelErrorKind::BasisIndexOutOfBounds {
            index: 9,
            available: 3
        }
    ));
}

#[test]
fn basis_material_index_outside_the_name_table_is_an_error() {
    let payload = BasisBuilder::new()
        .name("m")
        .face([0, 0, 0], 0, 7)
        .vertex([0.0; 3], [0.0; 3], 0, [0.0; 2], [0.0; 2])
        .build();
    assert!(matches!(
        basis_error(payload),
        LevelErrorKind::BasisMaterialOutOfBounds {
            index: 7,
            available: 1
        }
    ));
}

#[test]
fn basis_non_finite_position_is_an_error() {
    // A non-finite position would poison the derived AABB and the vertex buffer, and no shipped map
    // has one.
    let payload = BasisBuilder::new()
        .name("m")
        .face([0, 0, 0], 0, 0)
        .vertex([0.0, f32::NAN, 0.0], [0.0; 3], 0, [0.0; 2], [0.0; 2])
        .build();
    assert!(matches!(
        basis_error(payload),
        LevelErrorKind::NonFiniteBasisVertex
    ));
}

#[test]
fn basis_zeroes_non_finite_uvs_instead_of_rejecting_the_level() {
    // 26 of the 32 shipped maps carry non-finite LIGHTMAP UVs on a handful of vertices (3 to 354
    // components per map).  The original never validates these fields, so refusing the level would
    // make the port strictly weaker than the engine; we zero them and count them instead.
    let payload = BasisBuilder::new()
        .name("m")
        .face([0, 1, 1], 0, 0)
        .vertex([0.0; 3], [0.0; 3], 0, [1.0, 2.0], [f32::NAN, f32::INFINITY])
        .vertex(
            [1.0; 3],
            [0.0; 3],
            0,
            [f32::NEG_INFINITY, 0.5],
            [0.25, 0.25],
        )
        .build();
    let basis = parse_basis(payload);

    assert_eq!(basis.sanitized_lightmap_uvs, 1);
    assert_eq!(basis.vertices[0].lightmap_uv, [0.0, 0.0]);
    assert_eq!(basis.vertices[0].uv, [1.0, 2.0], "a good UV is untouched");

    assert_eq!(basis.sanitized_uvs, 1);
    assert_eq!(basis.vertices[1].uv, [0.0, 0.0]);
    assert_eq!(basis.vertices[1].lightmap_uv, [0.25, 0.25]);
}

#[test]
fn basis_reports_no_sanitizing_for_clean_geometry() {
    let basis = parse_basis(basis_triangle().build());
    assert_eq!(basis.sanitized_uvs, 0);
    assert_eq!(basis.sanitized_lightmap_uvs, 0);
}

#[test]
fn basis_face_count_overrunning_the_payload_is_an_error_not_an_allocation() {
    let mut builder = basis_triangle();
    builder.declared_face_count = Some(u32::MAX);
    assert!(matches!(
        basis_error(builder.build()),
        LevelErrorKind::Truncated { .. }
    ));
}

#[test]
fn basis_vertex_count_overrunning_the_payload_is_an_error_not_an_allocation() {
    let mut builder = basis_triangle();
    builder.declared_vertex_count = Some(u32::MAX);
    assert!(matches!(
        basis_error(builder.build()),
        LevelErrorKind::Truncated { .. }
    ));
}

#[test]
fn basis_name_count_overrunning_the_payload_is_an_error() {
    let mut builder = basis_triangle();
    builder.declared_name_count = Some(u32::MAX);
    assert!(matches!(
        basis_error(builder.build()),
        LevelErrorKind::Truncated { .. } | LevelErrorKind::ResourceLimit { .. }
    ));
}

#[test]
fn basis_truncated_mid_vertex_is_an_error() {
    let full = basis_triangle().build();
    let mut builder = basis_triangle();
    builder.truncate_to = Some(full.len() - 6);
    assert!(matches!(
        basis_error(builder.build()),
        LevelErrorKind::Truncated { .. }
    ));
}

#[test]
fn basis_unterminated_name_table_is_an_error() {
    let mut payload: Vec<u8> = Vec::new();
    payload.extend_from_slice(&2u32.to_le_bytes());
    payload.extend_from_slice(b"first\0");
    payload.extend_from_slice(b"unterminated");
    assert!(matches!(
        basis_error(payload),
        LevelErrorKind::Truncated { .. } | LevelErrorKind::ResourceLimit { .. }
    ));
}

#[test]
fn a_document_without_a_basis_dat_leaf_simply_has_no_basis() {
    // general/basis exists in every fixture already used by the M2 tests as an inert leaf; the
    // reader must stay silent rather than fail the document.
    let bytes = fixture_with_static_floor_basis();
    let document = LevelDocument::parse("fixture", &bytes).expect("document parses");
    assert!(document.basis.is_none());
    assert_eq!(document.consumed, bytes.len());
}

// --- root/general/lightmap/dat: the baked 1024x1024 RGB atlas (M2.1) ---
//
// sub_41E040 (call site 0x41FA7A, stage ld_loadlevellght) reads a 16-byte header
// `u32 width, height, bpp, size` followed by `size = width*height*bpp/8` raw bytes.

fn lightmap_payload(width: u32, height: u32, bpp: u32, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&bpp.to_le_bytes());
    out.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    out.extend_from_slice(pixels);
    out
}

/// The shipped archive shape: `general/lightmap` is a container with a single `dat` child.
fn fixture_with_lightmap(payload: Vec<u8>) -> Vec<u8> {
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
            entry("floors", 1, vec![], vec![]),
            entry("Global Conditions", 0, vec![], vec![]),
            entry("basis", 0, vec![], vec![]),
            entry(
                "lightmap",
                1,
                vec![],
                vec![entry("dat", 0, payload, vec![])],
            ),
            entry("grass_seeds", 0, vec![], vec![]),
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

fn parse_lightmap(payload: Vec<u8>) -> kdgame::level::lightmap::LightmapAtlas {
    let bytes = fixture_with_lightmap(payload);
    let document = LevelDocument::parse("fixture", &bytes).expect("document parses");
    assert_eq!(
        document.consumed,
        bytes.len(),
        "the lightmap reader must not disturb outer archive framing"
    );
    document
        .lightmap
        .expect("root/general/lightmap/dat decodes")
}

fn lightmap_error(payload: Vec<u8>) -> LevelErrorKind {
    LevelDocument::parse("fixture", &fixture_with_lightmap(payload))
        .expect_err("malformed lightmap payload must be a structured error")
        .kind
}

#[test]
fn lightmap_reorders_its_bottom_up_bgr_payload_into_top_down_rgba() {
    // 2x2, in file order (BGR): the first stored row is blue then green, the second is red then
    // white -- the same four colours as before, written the way the engine stores them.
    let pixels = vec![
        255, 0, 0, // blue
        0, 255, 0, // green
        0, 0, 255, // red
        255, 255, 255, // white
    ];
    let atlas = parse_lightmap(lightmap_payload(2, 2, 24, &pixels));

    assert_eq!(atlas.width, 2);
    assert_eq!(atlas.height, 2);
    assert_eq!(atlas.rgba.len(), 2 * 2 * 4);
    // Rows are bottom-up and channels are BGR (the engine's native image layout, TGA's own -- see
    // `level/lightmap.rs`'s module doc for the corpus and against-the-original measurements that
    // settled each), so the LAST stored row comes out first and every texel's channels reverse.
    assert_eq!(
        atlas.rgba,
        vec![
            255, 0, 0, 255, // red
            255, 255, 255, 255, // white
            0, 0, 255, 255, // blue
            0, 255, 0, 255, // green
        ]
    );
}

#[test]
fn lightmap_converts_into_a_decoded_texture() {
    let atlas = parse_lightmap(lightmap_payload(2, 1, 24, &[1, 2, 3, 4, 5, 6]));
    let texture = atlas.into_texture().expect("atlas is a valid texture");
    assert_eq!((texture.width, texture.height), (2, 1));
    // One row, so no flip is visible here; the BGR reorder still applies.
    assert_eq!(texture.rgba, vec![3, 2, 1, 255, 6, 5, 4, 255]);
}

#[test]
fn a_document_without_a_lightmap_dat_leaf_simply_has_no_lightmap() {
    // A map with no baked atlas must still load; it just renders base-texture only.
    let bytes = fixture_with_static_floor_basis();
    let document = LevelDocument::parse("fixture", &bytes).expect("document parses");
    assert!(document.lightmap.is_none());
    assert_eq!(document.consumed, bytes.len());
}

#[test]
fn lightmap_derives_its_length_from_the_dimensions_not_the_declared_size() {
    // `gigamarket` ships a corrupted `size` field (0x17300000 for 0x00300000) with a payload of
    // exactly the right length. The original sizes its buffer from width/height/bpp but then reads
    // `size` bytes into it, so trusting the field means reading 389 MB into a 3 MB allocation.
    // The port derives the length and records the bogus value.
    let mut payload = lightmap_payload(2, 2, 24, &[7; 12]);
    payload[12..16].copy_from_slice(&0x1730_0000u32.to_le_bytes());
    let atlas = parse_lightmap(payload);

    assert_eq!(atlas.declared_size_mismatch, Some(0x1730_0000));
    assert_eq!((atlas.width, atlas.height), (2, 2));
    assert_eq!(atlas.rgba, [7, 7, 7, 255].repeat(4));
}

#[test]
fn lightmap_reports_no_mismatch_for_a_consistent_header() {
    let atlas = parse_lightmap(lightmap_payload(2, 1, 24, &[1, 2, 3, 4, 5, 6]));
    assert_eq!(atlas.declared_size_mismatch, None);
}

#[test]
fn lightmap_with_an_unsupported_bit_depth_is_an_error() {
    let payload = lightmap_payload(2, 2, 32, &[0; 16]);
    assert!(matches!(
        lightmap_error(payload),
        LevelErrorKind::UnsupportedLightmapDepth { bpp: 32 }
    ));
}

#[test]
fn lightmap_truncated_before_its_declared_payload_is_an_error() {
    let mut payload = lightmap_payload(2, 2, 24, &[0; 12]);
    payload.truncate(payload.len() - 3);
    assert!(matches!(
        lightmap_error(payload),
        LevelErrorKind::Truncated { .. }
    ));
}

#[test]
fn lightmap_larger_than_the_allocation_budget_is_an_error_not_an_allocation() {
    // A hostile header must be rejected on arithmetic, before any reservation.
    let mut payload = Vec::new();
    payload.extend_from_slice(&65_536u32.to_le_bytes());
    payload.extend_from_slice(&65_536u32.to_le_bytes());
    payload.extend_from_slice(&24u32.to_le_bytes());
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        lightmap_error(payload),
        LevelErrorKind::ResourceLimit { .. } | LevelErrorKind::Truncated { .. }
    ));
}

#[test]
fn lightmap_with_zero_dimensions_is_an_error() {
    assert!(matches!(
        lightmap_error(lightmap_payload(0, 0, 24, &[])),
        LevelErrorKind::BadCount { .. } | LevelErrorKind::ResourceLimit { .. }
    ));
}

/// Builds an effect placement whose record matrix is `world`.
fn effect_at(world: [f32; 16]) -> EffectPlacement {
    EffectPlacement {
        path: "root/general/floors/floor1/effect/Box01".into(),
        system: "small_flame".into(),
        floor: Some(1),
        color: None,
        world: Matrix3(world),
    }
}

/// The shipped case: an identity 3x3 with a translation. `sub_4385F0` transforms `(0.5,0.5,0.5)`
/// through the record matrix, so the effect ends up half a unit past the translation on ALL THREE
/// axes -- Z included, which is what lifts `h_house`'s flame to the rim of its barrel.
#[test]
fn an_effect_sits_half_a_unit_past_the_translation_on_an_identity_record() {
    let placement = effect_at([
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        23.5152, 13.3359, 0.5602, 1.0,
    ]);
    let p = placement.position();
    assert!((p[0] - 24.0152).abs() < 1e-4, "{p:?}");
    assert!((p[1] - 13.8359).abs() < 1e-4, "{p:?}");
    assert!((p[2] - 1.0602).abs() < 1e-4, "{p:?}");
}

/// The regression guard: a scaled and rotated box must land on the box's real CENTRE, which is
/// nowhere near `translation + 0.5`. Anyone who replaces the transform with a constant offset
/// fails here.
///
/// The record: a 90-degree yaw (X -> Y, Y -> -X) composed with a non-uniform scale of (4, 2, 6),
/// row-vector, translated to (10, 20, 30). The unit box therefore spans (10,20,30)..(8,24,36) and
/// its centre is (9, 22, 33). `translation + 0.5` would say (10.5, 20.5, 30.5).
#[test]
fn a_scaled_and_rotated_record_lands_on_the_box_centre_not_on_translation_plus_a_half() {
    let placement = effect_at([
        0.0, 4.0, 0.0, 0.0, // world X axis of the box = +4 along world Y
        -2.0, 0.0, 0.0, 0.0, // world Y axis of the box = -2 along world X
        0.0, 0.0, 6.0, 0.0, //
        10.0, 20.0, 30.0, 1.0,
    ]);
    let p = placement.position();
    assert!((p[0] - 9.0).abs() < 1e-5, "{p:?}");
    assert!((p[1] - 22.0).abs() < 1e-5, "{p:?}");
    assert!((p[2] - 33.0).abs() < 1e-5, "{p:?}");
    // Spelled out so the failure message names the bug rather than just a number mismatch.
    assert_ne!(
        [p[0], p[1], p[2]],
        [10.5, 20.5, 30.5],
        "the position must be the transformed box centre, not translation + 0.5"
    );
}

/// `sub_41A4B0` divides by the transformed `w`. Shipped records all have a zero fourth column, so
/// this only ever bites a modded map -- but the divide has to be there, or such a map would be
/// placed differently by the port than by the original.
#[test]
fn the_projective_column_of_a_record_divides_the_effect_position() {
    // w = 0.5*0 + 0.5*0 + 0.5*1 + 1.5 = 2.0, so every component is halved.
    let placement = effect_at([
        2.0, 0.0, 0.0, 0.0, //
        0.0, 2.0, 0.0, 0.0, //
        0.0, 0.0, 2.0, 1.0, //
        0.0, 0.0, 0.0, 1.5,
    ]);
    let p = placement.position();
    assert!((p[0] - 0.5).abs() < 1e-6, "{p:?}");
    assert!((p[1] - 0.5).abs() < 1e-6, "{p:?}");
    assert!((p[2] - 0.5).abs() < 1e-6, "{p:?}");
}

// ---------------------------------------------------------------------------
// U8: источники звука уровня, `general/floors/*/sound/*` (`sub_41FED0`).
// Разбор снят дизассемблером в `docs/audit/2026-08-22-level-sounds.md`.
// ---------------------------------------------------------------------------

/// Тело записи источника звука: свойства, затем ровно 64 байта матрицы.
/// `[ДИЗ 0x41FED0]` — `operator>>` вынимает свойства, потом `read(поток, буфер, 64)`.
fn sound_payload(properties: &[(&str, &str)], world: [f32; 16]) -> Vec<u8> {
    let mut writer = ObinStream::new();
    writer.write_u32(properties.len() as u32);
    for (key, value) in properties {
        writer.write_cstr(key);
        writer.write_cstr(value);
    }
    for value in world {
        writer.write_bytes(&value.to_le_bytes());
    }
    writer.into_bytes()
}

/// Тот же каркас карты, что у `fixture_with_object`, но с узлом `sound` вместо `object`.
fn fixture_with_sound(payload: Vec<u8>) -> Vec<u8> {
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
                        "sound",
                        1,
                        vec![],
                        vec![entry("sound0", 0, payload, vec![])],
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

fn only_sound(properties: &[(&str, &str)], world: [f32; 16]) -> SoundPlacement {
    let bytes = fixture_with_sound(sound_payload(properties, world));
    let doc = LevelDocument::parse("sound", &bytes).expect("источник звука разбирается");
    assert_eq!(doc.sound_placements.len(), 1, "ровно один источник");
    assert!(doc.deferred_sound_placements.is_empty());
    doc.sound_placements.into_iter().next().unwrap()
}

/// Обычная запись поставки: одно имя, тип и период.
#[test]
fn a_level_sound_source_carries_its_name_type_and_period() {
    let mut world = identity();
    world[12..15].copy_from_slice(&[10.0, 20.0, 3.0]);
    let placement = only_sound(
        &[
            ("Frequency", "42"),
            ("Sound", "levels\\redhot\\car"),
            ("Type", "random2d"),
            ("floor", "1"),
            ("name", "sound0"),
            ("object", "sound"),
        ],
        world,
    );
    assert_eq!(placement.path, "root/general/floors/floor1/sound/sound0");
    assert_eq!(placement.names, vec!["levels\\redhot\\car".to_string()]);
    assert_eq!(placement.kind, SoundPlacement::RANDOM_2D);
    assert!((placement.frequency - 42.0).abs() < 1e-6);
    assert_eq!(placement.floor, Some(1));
    assert!(placement.is_random() && placement.is_flat() && !placement.is_cycled());
}

/// `[ДИЗ 0x438C3F]` `movss xmm0, [0x68210c]` — байты `00 00 80 3F`, то есть `1.0`.
/// `[ДАН]` без `Frequency` в поставке идут 33 записи из 233.
#[test]
fn a_sound_source_without_a_frequency_falls_back_to_one_second() {
    let placement = only_sound(
        &[("Sound", "ambient/downtown"), ("Type", "cycled2d")],
        identity(),
    );
    assert!((placement.frequency - 1.0).abs() < 1e-6);
    assert_eq!(placement.kind, SoundPlacement::CYCLED_2D);
    assert!(placement.is_cycled() && placement.is_flat() && !placement.is_random());
}

/// Три кода типа — и то, что «зацикленный 3D» (`4`) получить нечем: третья проверка
/// оригинала сравнивает `random2d` ПОВТОРНО (`[ДИЗ 0x438B7C]` и `0x438BA1` толкают один
/// литерал `0x683744`).
#[test]
fn the_type_string_maps_to_two_three_and_five_and_never_to_four() {
    let code = |value: &str| only_sound(&[("Sound", "a"), ("Type", value)], identity()).kind;
    assert_eq!(code("random"), 2);
    assert_eq!(code("random2d"), 3);
    assert_eq!(code("cycled2d"), 5);
    // `stricmp`, а не сравнение байтов.
    assert_eq!(code("RaNdOm2D"), 3);
    // Незнакомая строка -> `1`: запись читается, но не звучит никогда.
    assert_eq!(code("cycled"), 1);
    assert_eq!(code(""), 1);
    for value in ["random", "random2d", "cycled2d", "cycled", "loop3d", ""] {
        assert_ne!(
            code(value),
            SoundPlacement::CYCLED_3D,
            "код 4 недостижим: {value}"
        );
    }
}

/// `[ДИЗ 0x438CF0]` режет имя по `##`. `[ДАН]` в поставке таких записей девять, до 25 имён.
#[test]
fn a_sound_name_is_cut_by_the_double_hash_and_empty_pieces_are_dropped() {
    let placement = only_sound(
        &[("Sound", "one##two####three"), ("Type", "random")],
        identity(),
    );
    assert_eq!(
        placement.names,
        vec!["one".to_string(), "two".into(), "three".into()]
    );
    assert_eq!(placement.source, "one##two####three");
}

/// ⛔ **Обрезающий случай резки по `##` — тот самый, ради которого перенос сделан буквально.**
///
/// `sub_438CF0` (`0x438CF0`) вычитает позицию ДВАЖДЫ: `[ДИЗ 0x438D9E]` `mov ebx, eax` +
/// `[ДИЗ 0x438DA0]` `sub ebx, esi` кладут в `ebx` ДЛИНУ остатка, а следующая пара
/// `[ДИЗ 0x438DA6]` `mov eax, ebx` / `[ДИЗ 0x438DA8]` `sub eax, esi` вычитает позицию ещё раз.
/// Длина последнего куска выходит `размер - 2 × позиция`.
///
/// На `"a##bcdefghij"` (12 байт): разделитель на 1, первый кусок `"a"`, позиция становится `3`.
/// Дальше `##` не находится, `ebx = 12 - 3 = 9`, длина куска `9 - 3 = 6` — и последнее имя
/// обрезается до `"bcdefg"`, шесть байт из девяти.
///
/// ⛔ **Эта строка — единственное, что отличает перенос от наивной резки.** Подстановка
/// `raw.split("##").filter(|piece| !piece.is_empty())` проходит ВСЕ остальные проверки, включая
/// корпусную (`[ДАН]` на девяти записях поставки с `##` обе резки совпадают), и краснеет только
/// здесь. Разбор — `docs/audit/2026-08-22-level-sounds.md` §7.
#[test]
fn the_double_hash_cut_truncates_the_last_name_exactly_as_the_original_does() {
    let placement = only_sound(&[("Sound", "a##bcdefghij"), ("Type", "random")], identity());
    assert_eq!(
        placement.names,
        vec!["a".to_string(), "bcdefg".into()],
        "последнее имя обязано быть ОБРЕЗАННЫМ: наивная резка дала бы `bcdefghij`"
    );

    // Тот же случай на границе, где второе вычитание уходит в минус и `substr` зажимает длину
    // по остатку: имя выходит ЦЕЛЫМ. Обе половины ошибки, а не одна.
    let placement = only_sound(
        &[("Sound", "abcdefghij##k"), ("Type", "random")],
        identity(),
    );
    assert_eq!(
        placement.names,
        vec!["abcdefghij".to_string(), "k".into()],
        "позиция 12 > размера 13 пополам -> длина отрицательна -> кусок целиком"
    );
}

/// Источник сидит в ЦЕНТРЕ ящика редактора, как и эффект: `[ДИЗ 0x438C71]` толкает
/// `(0.5, 0.5, 0.5)` через матрицу записи (`sub_41A4B0`).
#[test]
fn a_level_sound_source_sits_at_the_centre_of_its_box() {
    let placement = only_sound(
        &[("Sound", "a"), ("Type", "random")],
        [
            0.0, 4.0, 0.0, 0.0, //
            -2.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 6.0, 0.0, //
            10.0, 20.0, 30.0, 1.0,
        ],
    );
    let p = placement.position();
    assert!((p[0] - 9.0).abs() < 1e-5, "{p:?}");
    assert!((p[1] - 22.0).abs() < 1e-5, "{p:?}");
    assert!((p[2] - 33.0).abs() < 1e-5, "{p:?}");
}

/// `Sounds` -> `Sound` -> `sounds` -> `sound`: порядок проверок оригинала.
/// `[ДАН]` поставка пишет только `Sound` (217) и `sound` (16).
#[test]
fn the_sound_name_key_is_looked_up_in_the_originals_four_spellings() {
    for key in ["Sounds", "Sound", "sounds", "sound"] {
        let placement = only_sound(&[(key, "x/y"), ("Type", "random")], identity());
        assert_eq!(placement.names, vec!["x/y".to_string()], "ключ {key}");
    }
    // Порядок: `Sounds` бьёт `sound`.
    let placement = only_sound(
        &[("sound", "late"), ("Sounds", "first"), ("Type", "random")],
        identity(),
    );
    assert_eq!(placement.names, vec!["first".to_string()]);
}

/// Запись без `Type` в оригинале роняет загрузку исключением `var_not_found`
/// (`[ПСК 0x429D60]`). Порт вместо этого считает её непрочитанной — как и эффект без
/// свойства `Effect`.
#[test]
fn a_sound_record_without_a_type_is_counted_as_deferred_instead_of_failing_the_load() {
    let bytes = fixture_with_sound(sound_payload(&[("Sound", "a")], identity()));
    let doc = LevelDocument::parse("no-type", &bytes).expect("уровень всё равно грузится");
    assert!(doc.sound_placements.is_empty());
    assert_eq!(doc.deferred_sound_placements.len(), 1);
}
