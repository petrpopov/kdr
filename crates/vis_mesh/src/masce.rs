//! **Писатель** `MASCEV04` — точная обратная [`Mesh::from_masce`]. `vis_mesh.dll` только ЧИТАЕТ
//! меши (`Mesh(name, istream&)` @ `0x100090d0`, `MeshMgr::embedMesh`), писатель живёт в экспортёре;
//! он нужен, чтобы выдавать байты, которые принимает ОРИГИНАЛЬНЫЙ бинарь: их даёт конверсия `SKN2 →
//! MASCEV04` (`.SKIN`-читатель — kdgame; `recon/SKN2-FORMAT.md`) и они же — входы дифференциального
//! оракла (`oracle/DEFERRED-ORACLE.md`). # Выдаваемая форма измерена по всем 3162 репозиториям
//! `MASCEV04` в 32 шипнутых `.mllev` (`root/general/shared/mesh/<n>`): порядок классов инвариантен
//! — `Channel<Index16>`, `Channel<TexCoord2>`, `Channel<Position3>`, `Channel<Normal3>`,
//! `Material`, `Node`, `Shape` ([`Mesh::to_masce`] повторяет его); имена каналов инвариантны —
//! `indices`/`uv`/`xyz`/`normal`, по 7324 ([`CHANNEL_INDICES`] и др.); ровно один `[Vis.Node]` на
//! меш — иерархии костей в шипнутых данных нет, лишь корень (конверсия `SKN2` запекает позу и даёт
//! один корень); тела материалов и их `OptionSet` всегда пусты (7324 из 7324). # Чего
//! runtime-модель не несёт: все 7324 `[Vis.Shape]` имеют 4-элементный `OptionSet`
//! (`physicsopaque`/`visibilityopaque`/`cursoropaque` = `"true"`, `material_type`);
//! [`crate::mesh::RawPiece`] его роняет, писатель выдаёт пустой — на шипнутых данных эквивалентно
//! ([`crate::piece::MeshPiece::is_opaque_to`] считает отсутствующую опцию непрозрачной), но
//! `to_masce` — round-trip МОДЕЛИ, не байтов; порядок объектов внутри класса тоже невоспроизводим
//! (канал-перед-шейпом обратен в 1960 из 3162, прямой в 1202). Побайтовая точность — НЕ цель;
//! проверяется, что оригинальная DLL читает наши байты с теми же ответами `traceRay`.

use crate::mesh::{Mesh, RawPiece, MASCE_TAG};
use mll_core::io::ObinStream;
use storage::class_info::ClassId;
use storage::registry::Registry;
use storage::repository::Repository;
use storage::slot::Ref;
use vis::channel::{Channel, ChannelBase, ChannelData};
use vis::material::Material;
use vis::node::Node;
use vis::optionset::OptionSet;
use vis::piece::PieceBody;
use vis::polygroup::{PolyGroup, PolyId};
use vis::shape::Shape;

/// The `Index16` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_INDICES: &str = "indices";
/// The `TexCoord2` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_UV: &str = "uv";
/// The `Position3` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_XYZ: &str = "xyz";
/// The `Normal3` channel's name in every one of the 7324 shipped channels of that class.
pub const CHANNEL_NORMAL: &str = "normal";

impl Mesh {
    /// Serialize this mesh as a `MASCEV04` `Storage::Repository` — the byte stream
    /// [`Mesh::from_masce`] reads and the original `vis_mesh.dll` accepts through
    /// `MeshMgr::embedMesh(name, istream&)`.
    #[must_use]
    pub fn to_masce(&self) -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);

        // --- ordinal layout, in the shipped class order --------------------------------------
        // Channels come first and forward-reference their owning Shape, exactly as shipped data
        // does (a shipped repo's first Index16 channel points at a Shape ordinal near the end).
        let with_indices = self.pieces_with(|p| !p.indices.is_empty());
        let with_uvs = self.pieces_with(|p| !p.tex_coords.is_empty());
        let with_positions = self.pieces_with(|p| !p.vertices.is_empty());
        let with_normals = self.pieces_with(|p| !p.normals.is_empty());

        let channel_count =
            with_indices.len() + with_uvs.len() + with_positions.len() + with_normals.len();
        let material_base = channel_count;
        let node_base = material_base + self.materials.len();
        let shape_base = node_base + self.nodes.len();

        let mut w = MasceWriter {
            mesh: self,
            reg: &reg,
            repo: Repository::new(MASCE_TAG),
            material_base,
            node_base,
            shape_base,
        };
        // --- 1..4: the four channel classes, each grouped together --------------------------
        w.add_channels(
            &with_indices,
            "[Vis.Channel<Index16>]",
            CHANNEL_INDICES,
            |p| ChannelData::Index16(p.indices.clone()),
        );
        w.add_channels(&with_uvs, "[Vis.Channel<TexCoord2>]", CHANNEL_UV, |p| {
            ChannelData::TexCoord2(p.tex_coords.clone())
        });
        w.add_channels(
            &with_positions,
            "[Vis.Channel<Position3>]",
            CHANNEL_XYZ,
            |p| ChannelData::Position3(p.vertices.clone()),
        );
        w.add_channels(
            &with_normals,
            "[Vis.Channel<Normal3>]",
            CHANNEL_NORMAL,
            |p| ChannelData::Normal3(p.normals.clone()),
        );
        w.add_materials();
        w.add_nodes();
        w.add_shapes();
        w.add_poly_groups();

        let mut out = ObinStream::new();
        w.repo.store(&mut out, |c| reg.info(c).name.as_str());
        out.into_bytes()
    }

    /// Индексы кусков, для которых `has` истинно (порядок возрастания).
    fn pieces_with(&self, has: impl Fn(&RawPiece) -> bool) -> Vec<usize> {
        (0..self.raw_pieces.len())
            .filter(|&i| has(&self.raw_pieces[i]))
            .collect()
    }
}

/// Состояние записи `MASCEV04`: раскладка порядковых номеров и растущий репозиторий.
struct MasceWriter<'a> {
    mesh: &'a Mesh,
    reg: &'a Registry,
    repo: Repository,
    material_base: usize,
    node_base: usize,
    shape_base: usize,
}

impl MasceWriter<'_> {
    fn class(&self, name: &str) -> ClassId {
        self.reg
            .class_by_name(name)
            .expect("vis::register_all registers every [Vis.*] class this writer emits")
    }

    fn node_ref(&self, index: usize) -> Ref {
        Ref((self.node_base + index) as u32)
    }

    fn material_ref(&self, index: usize) -> Ref {
        Ref((self.material_base + index) as u32)
    }

    fn shape_ref(&self, index: usize) -> Ref {
        Ref((self.shape_base + index) as u32)
    }

    /// A role index of `u32::MAX` is `Mesh::from_repository`'s "unresolved" marker; it maps back
    /// to the null Ref it came from. Anything out of range is treated the same way rather than
    /// emitting a Ref that would resolve to an unrelated object on the way back in.
    fn optional_ref(index: u32, len: usize, to_ref: &dyn Fn(usize) -> Ref) -> Ref {
        if index != u32::MAX && (index as usize) < len {
            to_ref(index as usize)
        } else {
            Ref::NULL
        }
    }

    /// Один канал на каждый кусок из `pieces`, данные берёт `data`.
    fn add_channels(
        &mut self,
        pieces: &[usize],
        class_name: &str,
        channel_name: &str,
        data: impl Fn(&RawPiece) -> ChannelData,
    ) {
        for &piece in pieces {
            let object = Channel {
                class: self.class(class_name),
                base: ChannelBase {
                    name: channel_name.to_owned(),
                    piece_ref: self.shape_ref(piece),
                },
                data: data(&self.mesh.raw_pieces[piece]),
            };
            self.repo.add_object(Box::new(object));
        }
    }

    /// 5: materials (body + options empty on all 7324 shipped materials).
    fn add_materials(&mut self) {
        for material in &self.mesh.materials {
            let object = Material {
                class: self.class("[Vis.Material]"),
                name: material.name.clone(),
                body: String::new(),
                options: material.options.clone(),
            };
            self.repo.add_object(Box::new(object));
        }
    }

    /// 6: nodes.
    fn add_nodes(&mut self) {
        for node in &self.mesh.nodes {
            let object = Node {
                class: self.class("[Vis.Node]"),
                name: node.name.clone(),
                parent_ref: match node.parent {
                    Some(parent) if parent < self.mesh.nodes.len() => self.node_ref(parent),
                    _ => Ref::NULL,
                },
                options: OptionSet::new(),
                pre_rotate: node.pre_rotate,
                pre_translate: node.pre_translate,
                rotation: node.rest_rotation,
                translation: node.rest_translation,
                post_transform: node.post_transform,
            };
            self.repo.add_object(Box::new(object));
        }
    }

    /// 7: shapes.
    fn add_shapes(&mut self) {
        for piece in &self.mesh.raw_pieces {
            let object = Shape {
                class: self.class("[Vis.Shape]"),
                body: PieceBody {
                    name: piece.name.clone(),
                    node_ref: Self::optional_ref(piece.node_index, self.mesh.nodes.len(), &|i| {
                        self.node_ref(i)
                    }),
                    material_ref: Self::optional_ref(
                        piece.material_index,
                        self.mesh.materials.len(),
                        &|i| self.material_ref(i),
                    ),
                    options: OptionSet::new(),
                },
            };
            self.repo.add_object(Box::new(object));
        }
    }

    /// 8: poly-groups (0 ship inside a mesh repository; the model supports them).
    fn add_poly_groups(&mut self) {
        for group in &self.mesh.poly_groups {
            let object = PolyGroup {
                class: self.class("[Vis.PolyGroup]"),
                name: group.name.clone(),
                polys: group
                    .polys
                    .iter()
                    .filter(|&&(piece, _)| piece < self.mesh.raw_pieces.len())
                    .map(|&(piece, poly_id)| PolyId {
                        piece_ref: self.shape_ref(piece),
                        poly_id,
                    })
                    .collect(),
            };
            self.repo.add_object(Box::new(object));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{MeshMaterial, MeshNode, MeshPolyGroup, RawPiece};
    use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};

    const IDENTITY: Matrix3 = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    /// A mesh deliberately shaped so that every ordinal-resolution mistake is observable: two
    /// nodes in a parent/child relation, two materials, and two pieces bound to *different*
    /// (node, material) pairs, each with its own distinct geometry.
    fn discriminating_mesh() -> Mesh {
        Mesh {
            name: "piece0".into(),
            nodes: vec![
                MeshNode {
                    name: "root".into(),
                    parent: None,
                    rest_rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
                    rest_translation: Vector3([1.0, 2.0, 3.0]),
                    pre_rotate: IDENTITY,
                    pre_translate: IDENTITY,
                    post_transform: IDENTITY,
                },
                MeshNode {
                    name: "child".into(),
                    parent: Some(0),
                    rest_rotation: Quaternion([0.5, 0.5, 0.5, 0.5]),
                    rest_translation: Vector3([4.0, 5.0, 6.0]),
                    pre_rotate: Matrix3(std::array::from_fn(|i| i as f32)),
                    pre_translate: Matrix3(std::array::from_fn(|i| i as f32 + 16.0)),
                    post_transform: Matrix3(std::array::from_fn(|i| i as f32 + 32.0)),
                },
            ],
            materials: vec![
                MeshMaterial {
                    name: "mat0".into(),
                    options: OptionSet::new(),
                },
                MeshMaterial {
                    name: "mat1".into(),
                    options: OptionSet::new(),
                },
            ],
            poly_groups: vec![MeshPolyGroup {
                name: "head".into(),
                polys: vec![(1, 0), (0, 0)],
            }],
            raw_pieces: vec![
                RawPiece {
                    name: "piece0".into(),
                    node_index: 0,
                    material_index: 1,
                    vertices: vec![
                        Point3([0.0, 0.0, 0.0]),
                        Point3([1.0, 0.0, 0.0]),
                        Point3([0.0, 1.0, 0.0]),
                    ],
                    normals: vec![Vector3([0.0, 0.0, 1.0]); 3],
                    tex_coords: vec![Point2([0.25, 0.75]); 3],
                    indices: vec![0, 1, 2],
                },
                RawPiece {
                    name: "piece1".into(),
                    node_index: 1,
                    material_index: 0,
                    vertices: vec![
                        Point3([5.0, 0.0, 0.0]),
                        Point3([6.0, 0.0, 0.0]),
                        Point3([5.0, 1.0, 0.0]),
                        Point3([6.0, 1.0, 0.0]),
                    ],
                    normals: vec![Vector3([0.0, 1.0, 0.0]); 4],
                    tex_coords: vec![Point2([1.0, 0.0]); 4],
                    indices: vec![0, 1, 2, 1, 3, 2],
                },
            ],
        }
    }

    #[test]
    fn to_masce_round_trips_nodes_materials_pieces_and_groups() {
        let mesh = discriminating_mesh();
        let back = Mesh::from_masce(&mesh.to_masce()).expect("our own MASCEV04 bytes load");
        assert_eq!(back, mesh);
    }

    #[test]
    fn emitted_repository_uses_the_shipped_class_order_and_channel_names() {
        // Mutation guard: reordering the four channel blocks, or renaming a channel, changes this
        // list and reddens the test even though the round-trip above would still pass.
        let bytes = discriminating_mesh().to_masce();
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(&bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let classes: Vec<&str> = repo
            .all()
            .map(|o| reg.info(o.class()).name.as_str())
            .collect();
        assert_eq!(
            classes,
            [
                "[Vis.Channel<Index16>]",
                "[Vis.Channel<Index16>]",
                "[Vis.Channel<TexCoord2>]",
                "[Vis.Channel<TexCoord2>]",
                "[Vis.Channel<Position3>]",
                "[Vis.Channel<Position3>]",
                "[Vis.Channel<Normal3>]",
                "[Vis.Channel<Normal3>]",
                "[Vis.Material]",
                "[Vis.Material]",
                "[Vis.Node]",
                "[Vis.Node]",
                "[Vis.Shape]",
                "[Vis.Shape]",
                "[Vis.PolyGroup]",
            ]
        );
        let names: Vec<String> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Channel>())
            .map(|c| c.base.name.clone())
            .collect();
        assert_eq!(
            names,
            ["indices", "indices", "uv", "uv", "xyz", "xyz", "normal", "normal"]
        );
    }

    #[test]
    fn cross_object_refs_point_at_the_right_ordinals() {
        // Mutation guard: a channel written with the piece's INDEX instead of its Shape ORDINAL,
        // or a shape whose node/material ref is off by the wrong base, mis-resolves here. Both
        // pieces bind to a different (node, material) pair on purpose so a swap is visible.
        let bytes = discriminating_mesh().to_masce();
        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back.raw_pieces[0].node_index, 0);
        assert_eq!(back.raw_pieces[0].material_index, 1);
        assert_eq!(back.raw_pieces[1].node_index, 1);
        assert_eq!(back.raw_pieces[1].material_index, 0);
        assert_eq!(back.raw_pieces[0].vertices.len(), 3);
        assert_eq!(back.raw_pieces[1].vertices.len(), 4);
        assert_eq!(back.nodes[1].parent, Some(0));
        assert_eq!(back.nodes[0].parent, None);
        // The poly-group's (piece, poly) pairs survive the Shape-ordinal indirection in order.
        assert_eq!(back.poly_groups[0].polys, vec![(1, 0), (0, 0)]);
    }

    #[test]
    fn an_unresolved_node_or_material_index_writes_a_null_ref() {
        let mut mesh = discriminating_mesh();
        mesh.raw_pieces[0].node_index = u32::MAX;
        mesh.raw_pieces[0].material_index = 99; // out of range -> null, not a dangling ordinal
        let bytes = mesh.to_masce();

        // Проверяется на ВЫДАННОМ Ref, не только на вернувшемся: `Mesh::from_repository` сам сводит
        // любой ординал вне диапазона в `u32::MAX`, и проверка только после перезагрузки прошла бы,
        // даже выдай писатель висячий ординал (удаление проверки диапазона у писателя оставляет
        // такую версию теста зелёной — проверено).
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(&bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let shape = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Shape>())
            .next()
            .expect("a shape");
        assert_eq!(shape.body.node_ref, Ref::NULL);
        assert_eq!(shape.body.material_ref, Ref::NULL);

        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back.raw_pieces[0].node_index, u32::MAX);
        assert_eq!(back.raw_pieces[0].material_index, u32::MAX);
    }

    /// Restore our own bytes and hand back the repository plus the ordinal of each `[Vis.Shape]`
    /// and each `[Vis.Node]`. Tests that must judge an EMITTED `Ref` need the ordinals the writer
    /// actually laid down, not the ones they assume it laid down.
    fn restore_with_ordinals(bytes: &[u8]) -> (Repository, Vec<usize>, Vec<usize>) {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut stream = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut stream, MASCE_TAG, &reg).expect("valid repository");
        let mut shapes = Vec::new();
        let mut nodes = Vec::new();
        for (ordinal, object) in repo.all().enumerate() {
            if object.as_any().downcast_ref::<Shape>().is_some() {
                shapes.push(ordinal);
            } else if object.as_any().downcast_ref::<Node>().is_some() {
                nodes.push(ordinal);
            }
        }
        (repo, shapes, nodes)
    }

    #[test]
    fn an_out_of_range_node_parent_writes_a_null_ref() {
        // Same failure mode as `an_unresolved_node_or_material_index_writes_a_null_ref`, on the
        // branch nobody was watching.
        let mut mesh = discriminating_mesh();
        mesh.nodes[1].parent = Some(99);
        let bytes = mesh.to_masce();

        let (repo, _, node_ordinals) = restore_with_ordinals(&bytes);
        let parents: Vec<Ref> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Node>())
            .map(|n| n.parent_ref)
            .collect();
        assert_eq!(parents[0], Ref::NULL);
        assert_eq!(
            parents[1],
            Ref::NULL,
            "a dangling parent must not be emitted"
        );
        // ...and the in-range case still emits the real ordinal, so the guard cannot be "fixed" by
        // nulling every parent.
        let (repo, _, in_range_nodes) = restore_with_ordinals(&discriminating_mesh().to_masce());
        let parents: Vec<Ref> = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<Node>())
            .map(|n| n.parent_ref)
            .collect();
        assert_eq!(parents[1], Ref(in_range_nodes[0] as u32));
        assert_eq!(node_ordinals.len(), 2);
    }

    #[test]
    fn a_poly_group_entry_for_a_missing_piece_is_dropped_not_emitted_dangling() {
        // `[Vis.PolyGroup]` is the ONE thing this writer emits that no shipped mesh contains (0 of
        // 3162 -- `oracle/DEFERRED-ORACLE.md` §7), so the differential oracle can never see it and
        // this test is the only guard it has.
        let mut mesh = discriminating_mesh();
        mesh.poly_groups[0].polys = vec![(1, 0), (99, 7), (0, 3)];
        let bytes = mesh.to_masce();

        let (repo, shape_ordinals, _) = restore_with_ordinals(&bytes);
        let group = repo
            .all()
            .filter_map(|o| o.as_any().downcast_ref::<PolyGroup>())
            .next()
            .expect("a poly-group");
        let emitted: Vec<(Ref, u16)> = group
            .polys
            .iter()
            .map(|p| (p.piece_ref, p.poly_id))
            .collect();
        assert_eq!(
            emitted,
            vec![
                (Ref(shape_ordinals[1] as u32), 0),
                (Ref(shape_ordinals[0] as u32), 3),
            ],
            "the entry for piece 99 must be dropped, not written as a dangling Shape ordinal"
        );
    }

    #[test]
    fn a_piece_with_no_geometry_emits_no_channels_and_still_round_trips() {
        let mut mesh = discriminating_mesh();
        mesh.raw_pieces[1].vertices.clear();
        mesh.raw_pieces[1].normals.clear();
        mesh.raw_pieces[1].tex_coords.clear();
        mesh.raw_pieces[1].indices.clear();
        let bytes = mesh.to_masce();
        let back = Mesh::from_masce(&bytes).expect("valid");
        assert_eq!(back, mesh);
        assert!(back.raw_pieces[1].vertices.is_empty());
        // ...and the remaining piece's channels still resolve to IT, not to the emptied one.
        assert_eq!(back.raw_pieces[0].vertices.len(), 3);
        assert_eq!(back.raw_pieces[0].indices, vec![0, 1, 2]);
    }

    #[test]
    fn an_empty_mesh_round_trips_to_an_empty_mesh() {
        let empty = Mesh {
            name: String::new(),
            nodes: Vec::new(),
            materials: Vec::new(),
            poly_groups: Vec::new(),
            raw_pieces: Vec::new(),
        };
        assert_eq!(Mesh::from_masce(&empty.to_masce()).expect("valid"), empty);
    }
}
