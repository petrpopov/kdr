use std::rc::Rc;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis::channel::{Channel, ChannelBase, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::OptionSet;
use vis::piece::PieceBody;
use vis::shape::Shape;
use vis_mesh::geometry::Ray3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};
use vis_mesh::state::MeshState;

const IDENTITY: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);

fn node(class: usize, name: &str, parent_ref: Ref, translation: Vector3) -> Node {
    Node {
        class,
        name: name.into(),
        parent_ref,
        options: OptionSet::new(),
        pre_rotate: IDENTITY,
        pre_translate: IDENTITY,
        rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
        translation,
        post_transform: IDENTITY,
    }
}

fn shape(class: usize, name: &str, node_ref: Ref, material_ref: Ref) -> Shape {
    Shape {
        class,
        body: PieceBody {
            name: name.into(),
            node_ref,
            material_ref,
            options: OptionSet::new(),
        },
    }
}

fn channel(class: usize, name: &str, piece_ref: Ref, data: ChannelData) -> Channel {
    Channel {
        class,
        base: ChannelBase {
            name: name.into(),
            piece_ref,
        },
        data,
    }
}

#[test]
fn renderer_projection_preserves_shape_render_channels_and_trace_geometry() {
    let mut registry = Registry::new();
    vis::register_all(&mut registry);
    let class = |name: &str| registry.class_by_name(name).unwrap();
    let mut repo = Repository::new(MASCE_TAG);
    // ord 0/1: hierarchy with non-trivial rest-pose translations.
    repo.add_object(Box::new(node(
        class("[Vis.Node]"),
        "root",
        Ref::NULL,
        Vector3([1.0, 0.0, 0.0]),
    )));
    repo.add_object(Box::new(node(
        class("[Vis.Node]"),
        "child",
        Ref(0),
        Vector3([0.0, 2.0, 0.0]),
    )));
    // ord 2/3: materials.
    repo.add_object(Box::new(Material {
        class: class("[Vis.Material]"),
        name: "WallShad".into(),
        body: String::new(),
        options: OptionSet::new(),
    }));
    repo.add_object(Box::new(Material {
        class: class("[Vis.Material]"),
        name: "AccentShad".into(),
        body: String::new(),
        options: OptionSet::new(),
    }));
    // ord 4/5: one traceable shape plus one render-only shape.
    repo.add_object(Box::new(shape(
        class("[Vis.Shape]"),
        "wall",
        Ref(0),
        Ref(2),
    )));
    repo.add_object(Box::new(shape(
        class("[Vis.Shape]"),
        "detail",
        Ref(1),
        Ref(3),
    )));
    // ord 6..9: complete geometry for wall (owned by shape ord 4).
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<Position3>]"),
        "position",
        Ref(4),
        ChannelData::Position3(vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ]),
    )));
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<Normal3>]"),
        "normal",
        Ref(4),
        ChannelData::Normal3(vec![Vector3([0.0, 0.0, 1.0]); 3]),
    )));
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<TexCoord2>]"),
        "texcoord",
        Ref(4),
        ChannelData::TexCoord2(vec![
            Point2([0.0, 0.0]),
            Point2([1.0, 0.0]),
            Point2([0.0, 1.0]),
        ]),
    )));
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<Index16>]"),
        "index",
        Ref(4),
        ChannelData::Index16(vec![0, 1, 2]),
    )));
    // ord 10..12: detail has no indices and deliberately mismatched normal/UV channel lengths.
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<Position3>]"),
        "position",
        Ref(5),
        ChannelData::Position3(vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([2.0, 0.0, 0.0]),
            Point3([0.0, 2.0, 0.0]),
        ]),
    )));
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<Normal3>]"),
        "normal",
        Ref(5),
        ChannelData::Normal3(vec![Vector3([0.0, 1.0, 0.0])]),
    )));
    repo.add_object(Box::new(channel(
        class("[Vis.Channel<TexCoord2>]"),
        "texcoord",
        Ref(5),
        ChannelData::TexCoord2(vec![Point2([0.25, 0.75]), Point2([0.5, 0.5])]),
    )));

    let mesh = Mesh::from_repository(&repo);
    let mut state = MeshState::new(Rc::new(mesh.clone()));
    let rest_trace_bounds = state.world_obb;
    assert_eq!(rest_trace_bounds.center, [1.5, 0.5, 0.0]);
    assert_eq!(rest_trace_bounds.half, [0.5, 0.5, 0.0]);
    state.set_world(IDENTITY);
    assert_eq!(state.world_obb, rest_trace_bounds);

    let render: vis_mesh::render::RenderMesh = mesh.render_mesh();
    assert_eq!(render.pieces.len(), 2);
    assert_eq!(render.pieces[0].positions.len(), 3);
    assert_eq!(render.pieces[0].normals.len(), 3);
    assert_eq!(render.pieces[0].tex_coords.len(), 3);
    assert_eq!(render.pieces[0].indices, vec![0, 1, 2]);
    assert_eq!(render.pieces[0].material_name.as_deref(), Some("WallShad"));
    assert_eq!(render.pieces[0].world.0[12..15], [1.0, 0.0, 0.0]);

    // Source channel lengths are retained verbatim; renderer validation is a later responsibility.
    assert_eq!(render.pieces[1].positions.len(), 3);
    assert_eq!(render.pieces[1].normals, vec![Vector3([0.0, 1.0, 0.0])]);
    assert_eq!(
        render.pieces[1].tex_coords,
        vec![Point2([0.25, 0.75]), Point2([0.5, 0.5])]
    );
    assert!(render.pieces[1].indices.is_empty());
    assert_eq!(
        render.pieces[1].material_name.as_deref(),
        Some("AccentShad")
    );
    assert_eq!(render.pieces[1].world.0[12..15], [1.0, 2.0, 0.0]);

    // Bounds include render-only geometry, transformed by each piece's rest-pose node matrix.
    assert_eq!(render.bounds.center, [2.0, 2.0, 0.0]);
    assert_eq!(render.bounds.half, [1.0, 2.0, 0.0]);

    let trace = mesh.pieces();
    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0].triangles.len(), 1);
    assert_eq!(
        trace[0].triangles[0].v,
        [
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ]
    );

    let hit = trace[0].trace_ray(&Ray3::new(
        Vector3([0.0, 0.0, 1.0]),
        Point3([0.25, 0.25, -1.0]),
    ));
    assert_eq!(hit.poly_id, 0);
    assert!((hit.dist - 1.0).abs() < 1e-5);

    let miss = trace[0].trace_ray(&Ray3::new(
        Vector3([0.0, 0.0, 1.0]),
        Point3([2.0, 2.0, -1.0]),
    ));
    assert_eq!(miss.dist, -1.0);
}
