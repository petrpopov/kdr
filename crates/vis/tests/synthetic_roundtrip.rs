//! Hermetic synthetic oracle: build one of every [Vis.*] concrete class (populated) through the
//! typed registry, serialize the whole repository, restore it, and re-serialize -> byte-identical.
//! Covers the 6 classes with NO golden `.mllev` data (Particles, PolyGroup, AnimTrack,
//! Channel<UInt/Float/TexCoord3>) plus non-empty OptionSets and a non-empty Material body.

use mll_core::io::{IbinStream, ObinStream};
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use vis::algebra::{Point2, Point3, Quaternion, Vector3};
use vis::animtrack::{AnimTrack, Key};
use vis::channel::{Channel, ChannelBase, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::{OptionSet, OptionValue};
use vis::particles::Particles;
use vis::piece::PieceBody;
use vis::polygroup::{PolyGroup, PolyId};
use vis::shape::Shape;

fn cid(reg: &Registry, name: &str) -> usize {
    reg.class_by_name(name).unwrap()
}

fn populated_optionset() -> OptionSet {
    OptionSet {
        entries: vec![
            ("pos".into(), OptionValue::Vec3(Vector3([1.0, 2.0, 3.0]))),
            (
                "flag".into(),
                OptionValue::Scalar {
                    tag: 1,
                    bytes: [1, 0, 0, 0],
                },
            ),
            (
                "num".into(),
                OptionValue::Scalar {
                    tag: 3,
                    bytes: [9, 0, 0, 0],
                },
            ),
            (
                "amt".into(),
                OptionValue::Scalar {
                    tag: 4,
                    bytes: 0.25f32.to_le_bytes(),
                },
            ),
            ("label".into(), OptionValue::Str("hi".into())),
            ("nul".into(), OptionValue::Null),
        ],
    }
}

#[test]
fn all_thirteen_classes_roundtrip_byte_identical() {
    let mut reg = Registry::new();
    vis::register_all(&mut reg);

    let mut repo = Repository::new("SYNTH");
    // One of each of the 13 concrete classes (populated to exercise every path).
    repo.add_object(Box::new(AnimTrack {
        class: cid(&reg, "[Vis.AnimTrack]"),
        node_name: "Bone".into(),
        origin_anim: vec![Key {
            time: 0,
            value: Point3([0.0, 1.0, 2.0]),
        }],
        orient_anim: vec![Key {
            time: 10,
            value: Quaternion([0.0, 0.0, 0.0, 1.0]),
        }],
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<Float>]"),
        base: ChannelBase {
            name: "f".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Float(vec![1.5, -2.5]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<Index16>]"),
        base: ChannelBase {
            name: "i".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Index16(vec![0, 1, 2]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<Normal3>]"),
        base: ChannelBase {
            name: "n".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Normal3(vec![Vector3([0.0, 1.0, 0.0])]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<Position3>]"),
        base: ChannelBase {
            name: "p".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::Position3(vec![Point3([1.0, 2.0, 3.0])]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<TexCoord2>]"),
        base: ChannelBase {
            name: "t2".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::TexCoord2(vec![Point2([0.0, 1.0])]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<TexCoord3>]"),
        base: ChannelBase {
            name: "t3".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::TexCoord3(vec![Point3([0.1, 0.2, 0.3])]),
    }));
    repo.add_object(Box::new(Channel {
        class: cid(&reg, "[Vis.Channel<UInt>]"),
        base: ChannelBase {
            name: "u".into(),
            piece_ref: Ref(1),
        },
        data: ChannelData::UInt(vec![1, 2, 0xDEAD_BEEF]),
    }));
    repo.add_object(Box::new(Material {
        class: cid(&reg, "[Vis.Material]"),
        name: "mat".into(),
        body: "shader=x".into(),
        options: populated_optionset(),
    }));
    repo.add_object(Box::new(Node {
        class: cid(&reg, "[Vis.Node]"),
        name: "DynObj".into(),
        parent_ref: Ref::NULL,
        options: populated_optionset(),
        pre_rotate: vis::algebra::Matrix3(std::array::from_fn(|i| i as f32)),
        pre_translate: vis::algebra::Matrix3(std::array::from_fn(|i| i as f32 + 16.0)),
        rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
        translation: Vector3([1.0, 2.0, 3.0]),
        post_transform: vis::algebra::Matrix3(std::array::from_fn(|i| i as f32 + 32.0)),
    }));
    repo.add_object(Box::new(Particles {
        class: cid(&reg, "[Vis.Particles]"),
        body: PieceBody {
            name: "smoke".into(),
            node_ref: Ref(3),
            material_ref: Ref(4),
            options: populated_optionset(),
        },
    }));
    repo.add_object(Box::new(PolyGroup {
        class: cid(&reg, "[Vis.PolyGroup]"),
        name: "floor".into(),
        polys: vec![
            PolyId {
                piece_ref: Ref(3),
                poly_id: 0,
            },
            PolyId {
                piece_ref: Ref(4),
                poly_id: 7,
            },
        ],
    }));
    repo.add_object(Box::new(Shape {
        class: cid(&reg, "[Vis.Shape]"),
        body: PieceBody {
            name: "hull".into(),
            node_ref: Ref(9),
            material_ref: Ref(8),
            options: OptionSet::new(),
        },
    }));

    // store -> restore -> store must be byte-identical.
    let mut w = ObinStream::new();
    repo.store(&mut w, |c| reg.info(c).name.as_str());
    let bytes = w.into_bytes();

    let mut r = IbinStream::new(&bytes);
    let restored = Repository::restore(&mut r, "SYNTH", &reg).expect("restore");
    assert_eq!(restored.len(), 13);
    assert_eq!(r.tell(), bytes.len()); // consumed exactly

    let mut w2 = ObinStream::new();
    restored.store(&mut w2, |c| reg.info(c).name.as_str());
    assert_eq!(w2.into_bytes(), bytes, "restore->store not byte-identical");
}

#[test]
fn restored_objects_are_typed_not_opaque() {
    let mut reg = Registry::new();
    vis::register_all(&mut reg);
    let mut repo = Repository::new("SYNTH");
    repo.add_object(Box::new(Node {
        class: cid(&reg, "[Vis.Node]"),
        name: "N".into(),
        parent_ref: Ref::NULL,
        options: OptionSet::new(),
        pre_rotate: vis::algebra::Matrix3([0.0; 16]),
        pre_translate: vis::algebra::Matrix3([0.0; 16]),
        rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
        translation: Vector3([0.0, 0.0, 0.0]),
        post_transform: vis::algebra::Matrix3([0.0; 16]),
    }));
    let mut w = ObinStream::new();
    repo.store(&mut w, |c| reg.info(c).name.as_str());
    let bytes = w.into_bytes();
    let mut r = IbinStream::new(&bytes);
    let restored = Repository::restore(&mut r, "SYNTH", &reg).unwrap();
    let obj = restored.all().next().unwrap();
    assert!(
        obj.as_any().downcast_ref::<Node>().is_some(),
        "factory produced a typed Node"
    );
}
