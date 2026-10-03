//! Разобранный `.SKIN` ([`crate::model::skn2::Skin`]) в деформируемый меш и деформация по
//! [`crate::model::pose::Pose`].
//!
//! # Позиция вершины на диске не читается
//!
//! У всех 1 122 778 вершин 540 файлов `SKN2` позиция `(0, 0, 0)` (замер): `SkinVertex::position` —
//! аккумулятор, который `sub_4562D0` обнуляет при загрузке, а `sub_4567C0` заполняет скинингом.
//! Геометрия лежит в блоках весов как смещение по каждому влиянию в ЛОКАЛЬНОМ пространстве его кости
//! (экспортёр умножил на обратную bind-матрицу, bind-поза не нужна — см. [`Skin`]).
//!
//! # Секция скининга (`sub_4567C0` / `sub_455950` / `sub_4562D0`)
//!
//! На каждую вершину одна запись [`BoneBind`] (`bindCount`), порядок записей НЕ связан с порядком
//! (кусок, вершина); место задаёт сама запись:
//!
//! * `pad0` — индекс куска, `pad1` — индекс вершины В КУСКЕ (`sub_4562D0`: `dst = pieces[pad0].vertexArray
//!   + 44*pad1`). Прежнее чтение `pad1` как глобального индекса расходилось с данными на 984 949 из
//!   1 486 789 записей; список влияний ставится строго по `(pad0, pad1)`.
//! * Число влияний = число непустых `bone_slots` (не `pad0`). На всех 540 файлах это непрерывный
//!   префикс из 5 слотов (замер), поэтому имя кости влияния `i` читается из `bone_slots[i]`.
//! * Число выбирает одно из 5 ведёр весов (`bucket_counts[k]`, `k = count - 1`); ведра потребляются в
//!   порядке файла, у каждого свой курсор ([`build`] ведёт по курсору на ведро). Запись даёт `count`
//!   групп из 5 float: `(x, y, z, weight, boneIndexRaw)` — смещение в пространстве кости и вес.
//!   `boneIndexRaw` на всех 1 486 789 влияниях ровно ноль: движок выбирает кость по ИМЕНИ
//!   (`bone_slots[i]`), поле читается и отбрасывается.
//! * Веса вершины в сумме `1.0` (замер), деформация — буквальная взвешенная сумма ([`SkinMesh::deform`], как `sub_4567C0`).
//!
//! # Непокрытые и дублирующиеся вершины — не ошибка (`sub_4562D0`)
//!
//! Вершина без записи и две записи на одну вершину допустимы ([`SkinMeshError`]): приёмник
//! `sub_4562D0` — обнулённый аккумулятор без учёта покрытия, порт не должен быть строже движка.
//! Ошибка — `pad0`/`pad1` за границами массивов (у оригинала там неопределённое поведение).
//!
//! # Нормали и цвет
//!
//! `sub_4567C0` нормаль (остаётся нулевой) и цвет вершины (`0xFFFFFFFF`) не трогает; порт нормали не
//! скинит вовсе.
//!
//! # Кости сопоставляются с позой по имени
//!
//! `.SKIN` и клип `.SKEL` делят кости только по имени (см. [`crate::model::pose`]). [`SkinMesh::bind_to`]
//! разрешает имена один раз, без учёта регистра (в корпусе случайные заглавные; у клипов `women_army`
//! нет 4 из 633 костей скина — это не ошибка, подставляется тождество), и отдаёт [`BoneBinding`];
//! он годен для любой [`Pose`] того же [`Clip`](crate::model::pose::Clip): привязать один раз на
//! смену клипа, деформировать каждый кадр.
//!
//! # Производительность
//!
//! [`SkinMesh::deform`] ничего не аллоцирует: `Vec<Influence>` на вершину (~1.1 млн по корпусу, чаще
//! один элемент) заставил бы гоняться за указателем на каждую вершину каждый кадр. [`SkinMesh::build`]
//! сплющивает влияния в один `Vec<Influence>` и диапазон `(start, len)` на вершину (по-вершинные `Vec`
//! — временные внутри `build`); [`DeformedMesh::for_mesh`] заранее выделяет выход.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use glam::Vec3;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis::optionset::OptionSet;
use vis_mesh::mesh::{Mesh as VisMesh, MeshMaterial, MeshNode, RawPiece};

use super::pose::Pose;
use super::skn2::Skin;

/// Вклад одной кости в вершину: смещение в пространстве кости (уже относительно её bind-позы), вес `weight`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Influence {
    /// Индекс в [`SkinMesh::bone_names`], НЕ индекс кости позы ([`SkinMesh::bind_to`]).
    pub bone: usize,
    pub offset: Vec3,
    pub weight: f32,
}

/// Статические данные куска: имя куска = имя материала ([`crate::model::skn2::SkinPiece`]), индексы и
/// UV. Позиций нет — они существуют только после деформации ([`DeformedMesh`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPiece {
    pub material: String,
    pub indices: Vec<u16>,
    pub uvs: Vec<[f32; 2]>,
}

/// Деформируемый меш из `.SKIN`: статическая геометрия кусков и список влияний на вершину для
/// [`SkinMesh::deform`]. Влияния лежат одним плоским буфером (см. «Производительность» в модуле).
#[derive(Debug, Clone, PartialEq)]
pub struct SkinMesh {
    pieces: Vec<MeshPiece>,
    /// Влияния всех кусков подряд (кусок, затем вершина), в порядке [`Self::vertex_ranges`] и [`Self::piece_vertex_offset`].
    influences: Vec<Influence>,
    /// Диапазон `(start, len)` в [`Self::influences`] на вершину; вершина без записей даёт `len == 0`.
    vertex_ranges: Vec<(u32, u32)>,
    /// `piece_vertex_offset[piece] + local_vertex` — индекс в [`Self::vertex_ranges`] для вершины куска.
    piece_vertex_offset: Vec<u32>,
    /// Различные точные имена костей из bind-записей, отсортированы; в таком порядке индексирует
    /// [`Influence::bone`] и разрешает [`SkinMesh::bind_to`]. Дедуп по точной строке (регистр не сворачивается),
    /// так что одна физическая кость с двумя написаниями даёт две записи — на результат не влияет
    /// (`bind_to` сопоставляет без регистра).
    bone_names: Vec<String>,
}

/// Почему [`SkinMesh::build`] не смог построить меш из [`Skin`].
///
/// Вершина без записи и две записи на одну вершину НЕ ошибки: приёмник `sub_4562D0`
/// (`pieces[pad0].vertexArray + 44*pad1`) — обнулённый аккумулятор без учёта покрытия; непривязанная
/// вершина остаётся в нуле, дубль держит последнюю запись. В корпусе из 540 файлов таких нет, но моды
/// ими не связаны.
///
/// Ошибка — `pad0`/`pad1` за границами (`PieceIndexOutOfRange`, `VertexIndexOutOfRange`; у оригинала
/// неопределённое поведение). Остальные (`ZeroInfluenceBind`, `NonPrefixBoneSlots`,
/// `WeightBlockExhausted`, `UnknownBoneSlot`) — запись, чья кодировка не совпадает с формой, которую
/// предполагает раскладка ведёр `sub_455950` (на всех 540 файлах держится).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkinMeshError {
    /// Запись не называет ни одной кости (в корпусе у каждой вершины хотя бы одна).
    ZeroInfluenceBind { bind_index: usize },
    /// Непустые `bone_slots` не образуют префикс с нулевого слота (в корпусе не встречается); имя влияния `i` = `bone_slots[i]` верно только для префикса.
    NonPrefixBoneSlots { bind_index: usize },
    /// Ведро весов, выбранное числом влияний, кончилось; страховка на ведро (в целом сверяет [`Skin::parse`]).
    WeightBlockExhausted { bind_index: usize, bucket: usize },
    /// `pad0` называет кусок, которого в файле нет.
    PieceIndexOutOfRange {
        bind_index: usize,
        pad0: u32,
        piece_count: usize,
    },
    /// `pad1` вне числа вершин куска.
    VertexIndexOutOfRange {
        bind_index: usize,
        piece: usize,
        pad1: u32,
        vertex_count: usize,
    },
    /// Непустой слот называет кость, которую не собрал [`Skin::bone_names`]. Через публичный API
    /// недостижимо (оба берут кости из одного списка `binds`); оставлено как `Err`, а не `.expect`.
    UnknownBoneSlot {
        bind_index: usize,
        slot_index: usize,
        name: String,
    },
}

impl fmt::Display for SkinMeshError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkinMeshError::ZeroInfluenceBind { bind_index } => {
                write!(formatter, "bind record {bind_index} names zero bones")
            }
            SkinMeshError::NonPrefixBoneSlots { bind_index } => write!(
                formatter,
                "bind record {bind_index}'s non-empty bone slots are not a contiguous prefix"
            ),
            SkinMeshError::WeightBlockExhausted { bind_index, bucket } => write!(
                formatter,
                "bind record {bind_index}: weight bucket {bucket} ran out of entries"
            ),
            SkinMeshError::PieceIndexOutOfRange {
                bind_index,
                pad0,
                piece_count,
            } => write!(
                formatter,
                "bind record {bind_index}: piece index {pad0} outside {piece_count} pieces"
            ),
            SkinMeshError::VertexIndexOutOfRange {
                bind_index,
                piece,
                pad1,
                vertex_count,
            } => write!(
                formatter,
                "bind record {bind_index}: vertex index {pad1} outside piece {piece}'s \
                 {vertex_count} vertices"
            ),
            SkinMeshError::UnknownBoneSlot {
                bind_index,
                slot_index,
                name,
            } => write!(
                formatter,
                "bind record {bind_index}, slot {slot_index}: bone {name:?} was not collected \
                 into bone_names"
            ),
        }
    }
}

impl Error for SkinMeshError {}

impl SkinMesh {
    /// Строит деформируемый меш из разобранного `.SKIN`: размещение `sub_4562D0`, ведра `sub_455950`,
    /// форма влияния `sub_4567C0` (см. модуль); что ошибка, а что допустимый вход — [`SkinMeshError`].
    pub fn build(skin: &Skin) -> Result<Self, SkinMeshError> {
        let bone_names: Vec<String> = skin.bone_names().into_iter().map(str::to_owned).collect();
        let bone_index: HashMap<&str, usize> = bone_names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.as_str(), index))
            .collect();

        // Временные списки влияний по вершинам; по `sub_4562D0` вершина без записей так и остаётся пустой,
        // `deform` суммирует ноль влияний в `Vec3::ZERO`, как оригинал.
        let mut per_vertex_influences: Vec<Vec<Vec<Influence>>> = skin
            .pieces
            .iter()
            .map(|piece| vec![Vec::new(); piece.vertices.len()])
            .collect();

        // Курсор на ведро (`k = influence_count - 1`): `sub_455950` наполняет ведра в порядке файла.
        let mut cursors = [0usize; 5];
        for (bind_index, bind) in skin.skinning.binds.iter().enumerate() {
            let nonempty = bind
                .bone_slots
                .iter()
                .filter(|slot| !slot.is_empty())
                .count();
            if nonempty == 0 {
                return Err(SkinMeshError::ZeroInfluenceBind { bind_index });
            }
            let is_prefix = bind.bone_slots[..nonempty]
                .iter()
                .all(|slot| !slot.is_empty())
                && bind.bone_slots[nonempty..]
                    .iter()
                    .all(|slot| slot.is_empty());
            if !is_prefix {
                return Err(SkinMeshError::NonPrefixBoneSlots { bind_index });
            }

            let bucket = nonempty - 1;
            let cursor = cursors[bucket];
            let entry = skin.skinning.weight_blocks[bucket]
                .get(cursor)
                .ok_or(SkinMeshError::WeightBlockExhausted { bind_index, bucket })?;
            cursors[bucket] += 1;

            let piece_index = bind.pad0 as usize;
            let piece =
                skin.pieces
                    .get(piece_index)
                    .ok_or(SkinMeshError::PieceIndexOutOfRange {
                        bind_index,
                        pad0: bind.pad0,
                        piece_count: skin.pieces.len(),
                    })?;
            let vertex_index = bind.pad1 as usize;
            if vertex_index >= piece.vertices.len() {
                return Err(SkinMeshError::VertexIndexOutOfRange {
                    bind_index,
                    piece: piece_index,
                    pad1: bind.pad1,
                    vertex_count: piece.vertices.len(),
                });
            }

            let mut vertex_influences = Vec::with_capacity(nonempty);
            for (slot_index, slot_name) in bind.bone_slots[..nonempty].iter().enumerate() {
                let bone = *bone_index.get(slot_name.as_str()).ok_or_else(|| {
                    SkinMeshError::UnknownBoneSlot {
                        bind_index,
                        slot_index,
                        name: slot_name.clone(),
                    }
                })?;
                let base = slot_index * 5;
                // `entry[base + 4]` — сырой индекс кости, на корпусе ровно ноль, не читается; кость — `slot_name` выше.
                vertex_influences.push(Influence {
                    bone,
                    offset: Vec3::new(entry[base], entry[base + 1], entry[base + 2]),
                    weight: entry[base + 3],
                });
            }

            // Приёмник `sub_4562D0` — обычный указатель: поздняя запись на ту же вершину перезаписывает раннюю
            // (не слияние, не ошибка; [`SkinMeshError`]).
            per_vertex_influences[piece_index][vertex_index] = vertex_influences;
        }

        // Сплющивание: один плоский буфер и диапазон на вершину вместо `Vec` на вершину (см. «Производительность»).
        let total_influences: usize = per_vertex_influences.iter().flatten().map(Vec::len).sum();
        let mut influences = Vec::with_capacity(total_influences);
        let mut vertex_ranges = Vec::with_capacity(skin.vertex_count());
        let mut piece_vertex_offset = Vec::with_capacity(skin.pieces.len());
        for piece_influences in &per_vertex_influences {
            piece_vertex_offset.push(vertex_ranges.len() as u32);
            for vertex_influences in piece_influences {
                let start = influences.len() as u32;
                influences.extend_from_slice(vertex_influences);
                vertex_ranges.push((start, vertex_influences.len() as u32));
            }
        }

        let pieces = skin
            .pieces
            .iter()
            .map(|piece| MeshPiece {
                material: piece.name.clone(),
                indices: piece.indices.clone(),
                uvs: piece.vertices.iter().map(|vertex| vertex.uv).collect(),
            })
            .collect();

        Ok(SkinMesh {
            pieces,
            influences,
            vertex_ranges,
            piece_vertex_offset,
            bone_names,
        })
    }

    #[must_use]
    pub fn pieces(&self) -> &[MeshPiece] {
        &self.pieces
    }

    /// Различные имена костей в порядке [`Influence::bone`] (что значит «различные» — у поля [`SkinMesh`]).
    #[must_use]
    pub fn bone_names(&self) -> &[String] {
        &self.bone_names
    }

    /// Число вершин куска (= `pieces()[piece].uvs.len()`).
    #[must_use]
    pub fn vertex_count(&self, piece: usize) -> usize {
        self.pieces[piece].uvs.len()
    }

    /// Влияния одной вершины куска; пусто, если ни одна запись её не затронула (допустимые данные).
    #[must_use]
    pub fn influences(&self, piece: usize, vertex: usize) -> &[Influence] {
        let flat_vertex = self.piece_vertex_offset[piece] as usize + vertex;
        let (start, len) = self.vertex_ranges[flat_vertex];
        let start = start as usize;
        &self.influences[start..start + len as usize]
    }

    /// Сопоставляет кости меша с [`Pose`] по имени без учёта регистра один раз (годно, пока активен тот же
    /// клип). Кость меша, которой нет в позе (`women_army`), даёт `None`: [`SkinMesh::deform`] берёт для неё
    /// тождество (смещение как есть), иначе вершину оттянули бы веса остальных влияний.
    #[must_use]
    pub fn bind_to(&self, pose: &Pose) -> BoneBinding {
        let pose_index = self
            .bone_names
            .iter()
            .map(|name| pose.index_of(name))
            .collect();
        BoneBinding { pose_index }
    }

    /// Деформация `sub_4567C0` для каждой вершины: `position = Σ_i weight_i · bone_i.transform_point(offset_i)`
    /// через [`crate::model::pose::BonePose::transform_point`] (построчные векторы / сопряжение кватерниона).
    /// Кость без разрешения идёт по тождественной ветке.
    ///
    /// `out` должен быть построен из ЭТОГО меша ([`DeformedMesh::for_mesh`]); числа вершин не
    /// перепроверяются (без аллокаций), в debug несовпадение ловит проверка границ.
    pub fn deform(&self, pose: &Pose, binding: &BoneBinding, out: &mut DeformedMesh) {
        self.accumulate(out, |influence| match binding.pose_index[influence.bone] {
            Some(pose_bone) => pose.bone(pose_bone).transform_point(influence.offset),
            None => influence.offset,
        });
    }

    /// [`Self::deform`] с тождеством для КАЖДОЙ кости: `position = Σ_i weight_i · offset_i`, вершины в
    /// локальном пространстве своей кости. Единственная осмысленная «непозированная» геометрия `.SKIN`, и
    /// она осмысленна, когда все влияния называют ОДНУ кость — меш готов к размещению одной матрицей.
    ///
    /// Так устроен каждый удерживаемый предмет: по 49 различным `hold_model` из `Scripts/Logic/weapons.txt`
    /// (через оверлеи) все 49 разбираются, у всех одна кость `Bip01 R Hand` — та же, что `sub_444CB0`
    /// зашивает как точку крепления ([`crate::model::attachment::HELD_ITEM_BONE`]) — с одним влиянием
    /// веса `1.0` на вершину. Размещение: `objWorld ∘ boneMatrix` к этим позициям. Контракт `out` как у [`Self::deform`].
    pub fn rest_positions(&self, out: &mut DeformedMesh) {
        self.accumulate(out, |influence| influence.offset);
    }

    /// Обход взвешенной суммы, общий для [`Self::deform`] и [`Self::rest_positions`]; различается только
    /// замыкание, поэтому порядок накопления не разойдётся.
    fn accumulate(&self, out: &mut DeformedMesh, transform: impl Fn(&Influence) -> Vec3) {
        let mut flat_vertex = 0usize;
        for out_piece in &mut out.pieces {
            for out_slot in out_piece.iter_mut() {
                let (start, len) = self.vertex_ranges[flat_vertex];
                let start = start as usize;
                let mut position = Vec3::ZERO;
                for influence in &self.influences[start..start + len as usize] {
                    position += transform(influence) * influence.weight;
                }
                *out_slot = position;
                flat_vertex += 1;
            }
        }
    }
}

/// Единичная `base_matrix3` (4x4 движка, построчные векторы — [`vis_mesh::mesh::MeshNode`]).
const IDENTITY_MATRIX: Matrix3 = Matrix3([
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
]);
/// Единичный поворот в порядке `[x, y, z, w]` [`vis::algebra::Quaternion`] (поток хранит `(w, x, y, z)`).
const IDENTITY_ROTATION: Quaternion = Quaternion([0.0, 0.0, 0.0, 1.0]);

impl SkinMesh {
    /// Конвертирует скинированный меш В ТОЙ ПОЗЕ, что запечена в `deformed`, в модель `vis_mesh`, готовую
    /// для [`vis_mesh::mesh::Mesh::to_masce`] (поток `MASCEV04` для `Vis::MeshMgr::embedMesh(name, istream&)`).
    ///
    /// Только позированный меш, по двум замерам:
    /// 1. У `.SKIN` нет непозированной геометрии: все позиции `(0, 0, 0)`, геометрия — смещения в
    ///    пространстве костей. «Непозированный» вывод дал бы совпадающие вершины, вырожденные треугольники
    ///    и `-1` в каждом `traceRay`: оракул сравнивал бы `-1` с `-1`.
    /// 2. `MASCEV04` не выражает гладкий скининг: единица геометрии — `[Vis.Shape]` на ОДИН `[Vis.Node]`.
    ///    26.4 % вершин (296 336 из 1 122 778: 21.9 % двумя костями, 3.3 % тремя, 0.8 % четырьмя, 0.3 % пятью)
    ///    имеют больше одной кости, в 263 из 540 файлов; во всех 3162 `MASCEV04` внутри `.mllev` ровно один
    ///    `[Vis.Node]` — формат и в оригинале жёсткий и позированный.
    ///
    /// Поэтому деформация запекается в пространство модели: один единичный корневой узел, по `[Vis.Shape]`
    /// на кусок `SKN2` и по `[Vis.Material]` с именем материала куска.
    ///
    /// Нормалей нет — единственное структурное отличие от шипнутого меша: все 7324 `[Vis.Shape]` в 32
    /// картах `.mllev` несут четыре канала (`indices`/`uv`/`xyz`/`normal`), здесь три. Загрузчик оригинала
    /// принимает такое и трассирует так же (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md` §5). Писать канал
    /// значило бы выдумывать содержимое: `sub_4567C0` нормаль не трогает (ноль), `traceRay` её не читает.
    ///
    /// `deformed` из ЭТОГО меша ([`DeformedMesh::for_mesh`]); `name` метит корень и префиксует имена
    /// shape по образцу `DynObj` / `DynObj_0`.
    #[must_use]
    pub fn to_vis_mesh(&self, deformed: &DeformedMesh, name: &str) -> VisMesh {
        let materials = self
            .pieces
            .iter()
            .map(|piece| MeshMaterial {
                name: piece.material.clone(),
                options: OptionSet::new(),
            })
            .collect();
        let raw_pieces = self
            .pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| RawPiece {
                name: format!("{name}_{index}"),
                node_index: 0,
                material_index: index as u32,
                vertices: deformed
                    .piece(index)
                    .iter()
                    .map(|position| Point3([position.x, position.y, position.z]))
                    .collect(),
                normals: Vec::new(),
                tex_coords: piece.uvs.iter().map(|&[u, v]| Point2([u, v])).collect(),
                indices: piece.indices.clone(),
            })
            .collect::<Vec<RawPiece>>();
        VisMesh {
            name: raw_pieces
                .first()
                .map(|piece| piece.name.clone())
                .unwrap_or_default(),
            nodes: vec![MeshNode {
                name: name.to_owned(),
                parent: None,
                rest_rotation: IDENTITY_ROTATION,
                rest_translation: Vector3([0.0, 0.0, 0.0]),
                pre_rotate: IDENTITY_MATRIX,
                pre_translate: IDENTITY_MATRIX,
                post_transform: IDENTITY_MATRIX,
            }],
            materials,
            poly_groups: Vec::new(),
            raw_pieces,
        }
    }
}

/// Разовое сопоставление костей [`SkinMesh`] с [`Pose`] ([`SkinMesh::bind_to`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoneBinding {
    pose_index: Vec<Option<usize>>,
}

/// Выход [`SkinMesh::deform`]: позиция вершины в модельном пространстве, куски в порядке [`SkinMesh::pieces`];
/// переиспользуется между кадрами ([`DeformedMesh::for_mesh`]).
#[derive(Debug, Clone, PartialEq)]
pub struct DeformedMesh {
    pieces: Vec<Vec<Vec3>>,
}

impl DeformedMesh {
    /// Выделяет нулевой буфер позиций на кусок `mesh`; один раз на экземпляр, затем переиспользовать.
    #[must_use]
    pub fn for_mesh(mesh: &SkinMesh) -> Self {
        let pieces = mesh
            .pieces
            .iter()
            .map(|piece| vec![Vec3::ZERO; piece.uvs.len()])
            .collect();
        Self { pieces }
    }

    #[must_use]
    pub fn piece(&self, index: usize) -> &[Vec3] {
        &self.pieces[index]
    }
}

/// Логический путь `.SKIN` персонажа для [`crate::shell::Assets::asset`] (регистр и разделители
/// нормализуются). Всегда под `animations/skins/characters/`: `beyker`, `jack`, `stream` называют и
/// скин персонажа, и деталь оружия под `Animations/Skins/items/weapons/` (замер), а ссылка из
/// `people.txt` всегда на персонажа.
#[must_use]
pub fn skin_logical_path(name: &str) -> String {
    format!("animations/skins/characters/{name}.skin")
}

/// Логический путь `.SKIN` ОРУЖИЯ по ячейке `hold_model` из `weapons.txt`.
///
/// `sub_449850` строит `"animations/skins/items/weapons/" + hold_model + ".skin"` (`sub_404050` на
/// `unk_70C3AC`, `sub_404100` добавляет расширение). Именно `hold_model`, не `item_model`: на корпусе
/// они побайтно неразличимы (у КДР `hold_model` = `basename(item_model)` во всех 49 строках, оба
/// разрешаются 49/49), различает только код. `item_model` — иконка инвентаря, `hold_model` —
/// `WeaponInfo+0xDC` (`sub_537BA0` → `sub_547A50` → `sub_449850`; `recon/annotations/kdgame.jsonl`
/// `0x5401D0`). Ячейка может нести подкаталог (`shells_new/grenade`), поэтому добавляется как есть (как [`clip_logical_path`]).
#[must_use]
pub fn weapon_skin_logical_path(hold_model: &str) -> String {
    format!("animations/skins/items/weapons/{hold_model}.skin")
}

/// Логический путь `.SKIN` НЕ-оружейного предмета (гранаты, снаряжение): тот же вызов `sub_449850`
/// на каталог выше (`weapons/` только у оружия). 9 строк `grenades.txt` (`shells_new/grenade`) и 50
/// `equipment.txt` (`equipment/…`) разрешаются в `Animations/Skins/items/`.
#[must_use]
pub fn item_skin_logical_path(hold_model: &str) -> String {
    format!("animations/skins/items/{hold_model}.skin")
}

/// Логический путь `.SKIN` ТЕХНИКИ/робота — ячейка `Skin` из `Scripts/species/vehicle.txt` (и
/// `small_rat.txt`), НЕ `skin` из `tech.txt` (это ключ в `vehicle name`;
/// [`crate::logic::people::PeopleTables::vehicles`]).
///
/// У движка ЧЕТЫРЕ префикса, каждый — глобал при старте: `unk_70C3C4 = "animations/skins/vehicles/"`
/// (`sub_67A310`), `unk_70C3B8 = "animations/anims/vehicles/"` (`sub_67A2A0`), `unk_70C3A0 =
/// "animations/skins/characters/"` (`sub_67A1F0`), `unk_70C394 = "animations/anims/characters/"`
/// (`sub_67A180`). Загрузчик `tech.txt` `sub_444980` берёт именно `unk_70C3C4` (`sub_404050` + колонка 1,
/// `sub_404100` добавляет `".skin"`). Разделение существенно (замер по 56 строкам): все 56 `Skin`
/// разрешаются под `vehicles/`, ровно 1 (`prison_gate`) есть и под `characters/`, из 314 токенов
/// клипов 310 под `vehicles/` и 0 под `characters/`.
#[must_use]
pub fn vehicle_skin_logical_path(name: &str) -> String {
    format!("animations/skins/vehicles/{name}.skin")
}

/// Логический путь клипа `.SKEL` техники/робота — `unk_70C3B8` (`sub_67A2A0`), префикс `sub_447200` к
/// токену клипа из ячейки действия `vehicle.txt`; `reference` добавляется как есть (как [`clip_logical_path`]).
#[must_use]
pub fn vehicle_clip_logical_path(reference: &str) -> String {
    format!("animations/anims/vehicles/{reference}.skel")
}

/// Logical archive path of an animation clip `.SKEL`, in the same normalized form. `reference` may
/// itself carry a subdirectory — `species/*.txt` clip cells do this for some entries (e.g.
/// `"dwarf/rl_st_lazy_01"`, which ships at `Animations/Anims/characters/dwarf/rl_st_lazy_01.SKEL`)
/// — so this simply appends `reference` under the fixed prefix rather than assuming a flat name.
#[must_use]
pub fn clip_logical_path(reference: &str) -> String {
    format!("animations/anims/characters/{reference}.skel")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::pose::Clip;
    use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
    use crate::model::skn2::{BoneBind, SkinPiece, SkinVertex, Skinning};
    use glam::Quat;

    // Test fixture builders: construct `Skin` values directly (no byte round-trip -- the reader
    // itself is `skn2.rs`'s job, already tested there) so each test can shape exactly the bind
    // layout it wants to exercise.

    fn piece(name: &str, vertex_count: usize, indices: Vec<u16>) -> SkinPiece {
        SkinPiece {
            name: name.to_owned(),
            vertices: (0..vertex_count)
                .map(|_| SkinVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv: [0.0; 2],
                })
                .collect(),
            indices,
        }
    }

    /// Like [`piece`], but with an explicit, distinguishable UV per vertex — for the tests
    /// checking [`MeshPiece::uvs`] carries them through in order rather than [`piece`]'s uniform
    /// `[0.0, 0.0]`.
    fn piece_with_uvs(name: &str, uvs: &[[f32; 2]]) -> SkinPiece {
        SkinPiece {
            name: name.to_owned(),
            vertices: uvs
                .iter()
                .map(|&uv| SkinVertex {
                    position: [0.0; 3],
                    normal: [0.0; 3],
                    uv,
                })
                .collect(),
            indices: vec![],
        }
    }

    fn bind(bones: &[&str], pad0: u32, pad1: u32) -> BoneBind {
        let mut bone_slots: [String; 5] = Default::default();
        for (slot, name) in bone_slots.iter_mut().zip(bones) {
            *slot = (*name).to_owned();
        }
        BoneBind {
            bone_slots,
            pad0,
            pad1,
        }
    }

    /// One raw 5-float weight entry: `(x, y, z, weight, boneIndexRaw)`. `bone_index_raw` is
    /// deliberately settable so a test can plant a nonsensical value there and confirm it is never
    /// read (see the module doc).
    fn entry_floats(offset: [f32; 3], weight: f32, bone_index_raw: f32) -> Vec<f32> {
        vec![offset[0], offset[1], offset[2], weight, bone_index_raw]
    }

    /// Собирает `Skinning` из готовых ведёр весов и списка bind; счётчики ведёр выводятся из записей.
    fn skinning(weight_blocks_by_bucket: [Vec<Vec<f32>>; 5], binds: Vec<BoneBind>) -> Skinning {
        let mut bucket_counts = [0u32; 5];
        for (bucket, entries) in weight_blocks_by_bucket.iter().enumerate() {
            bucket_counts[bucket] = entries.len() as u32;
        }
        Skinning {
            bucket_counts,
            block_b: [0; 5],
            aux: 0,
            weight_blocks: weight_blocks_by_bucket,
            binds,
        }
    }

    fn skin(pieces: Vec<SkinPiece>, skinning: Skinning) -> Skin {
        Skin {
            payload_size: 0,
            version: 0x8001,
            pieces,
            skinning,
        }
    }

    fn one_bone_pose(name: &str, position: Vec3, rotation: Quat) -> crate::model::pose::Pose {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: name.to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: rotation.x,
                        y: rotation.y,
                        z: rotation.z,
                        w: rotation.w,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x: position.x,
                        y: position.y,
                        z: position.z,
                    }],
                },
            }],
        };
        Clip::from_skel(skel).sample(0.0)
    }


    /// Формулу деформации держит `BonePose::transform_point` (с сопряжением): наивное `rotation * offset + position` ломает результат.
    #[test]
    fn deform_applies_the_row_vector_conjugate_bone_formula() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["bone"], 0, 0);
        let offset = [1.0, 0.0, 0.0];
        let weights = skinning(
            [
                vec![entry_floats(offset, 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let half = std::f32::consts::FRAC_PI_4;
        let rotation = Quat::from_xyzw(0.0, 0.0, half.sin(), half.cos()); // 90 deg about Z
        let position = Vec3::new(1.0, 2.0, 3.0);
        let pose = one_bone_pose("bone", position, rotation);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);

        let expected = position + rotation.conjugate() * Vec3::new(offset[0], offset[1], offset[2]);
        let wrong_naive = position + rotation * Vec3::new(offset[0], offset[1], offset[2]);
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected the conjugate-rotation reading {expected:?}, got {got:?}"
        );
        assert!(
            expected.distance(wrong_naive) > 0.5,
            "fixture must actually distinguish the two conventions"
        );
    }

    #[test]
    fn deform_blends_multiple_influences_by_weight() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![
                    // influence 0: bone "a"
                    1.0, 0.0, 0.0, 0.25, 0.0, // influence 1: bone "b"
                    0.0, 1.0, 0.0, 0.75, 0.0,
                ]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![
                SkelBone {
                    name: "a".to_owned(),
                    track: Track {
                        rotation: vec![RotationKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            w: 1.0,
                        }],
                        position: vec![PositionKey {
                            time: 0.0,
                            x: 10.0,
                            y: 0.0,
                            z: 0.0,
                        }],
                    },
                },
                SkelBone {
                    name: "b".to_owned(),
                    track: Track {
                        rotation: vec![RotationKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            w: 1.0,
                        }],
                        position: vec![PositionKey {
                            time: 0.0,
                            x: 0.0,
                            y: 20.0,
                            z: 0.0,
                        }],
                    },
                },
            ],
        };
        let pose = Clip::from_skel(skel).sample(0.0);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);

        // bone "a": identity rotation, position (10,0,0), offset (1,0,0) -> (11,0,0), weight 0.25
        // bone "b": identity rotation, position (0,20,0), offset (0,1,0) -> (0,21,0), weight 0.75
        let expected = Vec3::new(11.0, 0.0, 0.0) * 0.25 + Vec3::new(0.0, 21.0, 0.0) * 0.75;
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected {expected:?}, got {got:?}"
        );
    }

    /// [`SkinMesh::rest_positions`] — `deform` с тождеством у каждой кости: та же взвешенная сумма сырых смещений.
    #[test]
    fn rest_positions_are_the_weighted_sum_of_the_raw_bone_local_offsets() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![
                    // influence 0: bone "a", offset (1,0,0), weight 0.25
                    1.0, 0.0, 0.0, 0.25,
                    0.0, // influence 1: bone "b", offset (0,1,0), weight 0.75
                    0.0, 1.0, 0.0, 0.75, 0.0,
                ]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.rest_positions(&mut deformed);

        let expected = Vec3::new(1.0, 0.0, 0.0) * 0.25 + Vec3::new(0.0, 1.0, 0.0) * 0.75;
        let got = deformed.piece(0)[0];
        assert!(
            got.distance(expected) < 1.0e-5,
            "expected {expected:?}, got {got:?}"
        );
    }

    /// Поза без единой кости меша даёт ровно [`SkinMesh::rest_positions`]: «неразрешённая кость = тождество» — одно правило.
    #[test]
    fn rest_positions_agree_with_deform_against_a_pose_naming_none_of_the_bones() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["a", "b"], 0, 0);
        let weights = skinning(
            [
                vec![],
                vec![vec![1.0, 0.0, 0.0, 0.25, 0.0, 0.0, 1.0, 0.0, 0.75, 0.0]],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        let unrelated = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "not_a_or_b".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x: 100.0,
                        y: 200.0,
                        z: 300.0,
                    }],
                },
            }],
        };
        let pose = Clip::from_skel(unrelated).sample(0.0);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        let mut rest = DeformedMesh::for_mesh(&mesh);
        mesh.rest_positions(&mut rest);

        assert!(
            deformed.piece(0)[0].distance(rest.piece(0)[0]) < 1.0e-6,
            "deform {:?} vs rest {:?}",
            deformed.piece(0)[0],
            rest.piece(0)[0]
        );
    }


    /// `pad1` — индекс вершины внутри куска `pad0`, а не глобальный: иначе смещения двух кусков поменялись бы местами.
    #[test]
    fn bind_records_place_by_pad0_pad1_not_by_file_order_or_a_global_index() {
        let piece0 = piece("p0", 2, vec![]);
        let piece1 = piece("p1", 1, vec![]);
        // Нарочно не в порядке (кусок, вершина) и не в порядке глобального индекса.
        let binds = vec![
            bind(&["bone"], 1, 0), // piece 1, vertex 0
            bind(&["bone"], 0, 1), // piece 0, vertex 1
            bind(&["bone"], 0, 0), // piece 0, vertex 0
        ];
        let weights = skinning(
            [
                vec![
                    entry_floats([100.0, 0.0, 0.0], 1.0, 0.0), // consumed by the first bind above
                    entry_floats([0.0, 200.0, 0.0], 1.0, 0.0), // second bind
                    entry_floats([0.0, 0.0, 300.0], 1.0, 0.0), // third bind
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![piece0, piece1], weights)).expect("valid mesh");

        assert_eq!(mesh.influences(1, 0)[0].offset, Vec3::new(100.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 1)[0].offset, Vec3::new(0.0, 200.0, 0.0));
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(0.0, 0.0, 300.0));
    }


    /// Число влияний берётся из непустых слотов, а не из `pad0` (здесь `2`): иначе ведро `weight_blocks[2]` пусто.
    #[test]
    fn bucket_index_comes_from_non_empty_bone_slots_not_from_pad0() {
        // Куски 0 и 1 без вершин: нужна запись только для единственной вершины куска 2.
        let pieces = vec![
            piece("p0", 0, vec![]),
            piece("p1", 0, vec![]),
            piece("p2", 1, vec![]),
        ];
        // Вершина куска 2 с одним влиянием: `pad0` (2) нарочно расходится с индексом ведра (0).
        let binds = vec![bind(&["bone"], 2, 0)];
        let weights = skinning(
            [
                vec![entry_floats([7.0, 8.0, 9.0], 1.0, 0.0)],
                vec![],
                vec![], // if `pad0` were used as the bucket index, this (empty) bucket would be hit
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(pieces, weights)).expect("valid mesh");
        assert_eq!(mesh.influences(2, 0)[0].offset, Vec3::new(7.0, 8.0, 9.0));
    }

    /// Курсор на ведро (не общий): v0 (1 влияние, ведро 0), v1 (2 влияния, ведро 1), v2 (1 влияние,
    /// ведро 0) при общем курсоре дали бы неверные смещения или `WeightBlockExhausted`.
    #[test]
    fn each_weight_bucket_is_consumed_by_its_own_cursor_when_binds_interleave_buckets() {
        let one_piece = piece("mat", 3, vec![]);
        let binds = vec![
            bind(&["a"], 0, 0),      // bucket 0 (1 influence)
            bind(&["b", "c"], 0, 1), // bucket 1 (2 influences)
            bind(&["d"], 0, 2),      // bucket 0 (1 influence) again
        ];
        let weights = skinning(
            [
                vec![
                    entry_floats([1.0, 0.0, 0.0], 1.0, 0.0), // bucket 0, entry 0 -> must land on v0
                    entry_floats([9.0, 9.0, 9.0], 1.0, 0.0), // bucket 0, entry 1 -> must land on v2
                ],
                vec![vec![
                    2.0, 0.0, 0.0, 0.3, 0.0, // influence 0: bone "b"
                    0.0, 2.0, 0.0, 0.7, 0.0, // influence 1: bone "c"
                ]],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");

        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 2)[0].offset, Vec3::new(9.0, 9.0, 9.0));
        assert_eq!(mesh.influences(0, 1).len(), 2);
        assert_eq!(mesh.influences(0, 1)[0].offset, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(mesh.influences(0, 1)[1].offset, Vec3::new(0.0, 2.0, 0.0));
    }


    /// Кость берётся из `bone_slots[i]`, а не из сырого float в слоте 4 (здесь `4.0`; наивный `raw as usize %
    /// len` дал бы индекс `0`, нарочно не совпадающий с верным).
    #[test]
    fn bone_resolution_uses_the_name_slot_not_the_raw_index_float() {
        // Две вершины с одним влиянием: вершина 0 на "second_bone" с сырым индексом `4.0`, вершина 1 на
        // "first_bone" с `0.0`; `bone_names()` сортирует в `["first_bone", "second_bone"]`.
        let one_piece = piece("mat", 2, vec![]);
        let binds = vec![bind(&["second_bone"], 0, 0), bind(&["first_bone"], 0, 1)];
        let weights = skinning(
            [
                vec![
                    entry_floats([5.0, 0.0, 0.0], 1.0, 4.0),
                    entry_floats([0.0, 0.0, 0.0], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert_eq!(mesh.bone_names(), ["first_bone", "second_bone"]);
        let second_bone_index = mesh
            .bone_names()
            .iter()
            .position(|name| name == "second_bone")
            .unwrap();
        assert_eq!(mesh.influences(0, 0)[0].bone, second_bone_index);
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(5.0, 0.0, 0.0));
    }


    /// `bind_to` сравнивает без регистра (`Pose::index_of`, `eq_ignore_ascii_case`): `"bip01 spine"` меша
    /// находит `"Bip01 Spine"` позы.
    #[test]
    fn bind_to_matches_bone_names_case_insensitively() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["bip01 spine"], 0, 0);
        let weights = skinning(
            [
                vec![entry_floats([1.0, 0.0, 0.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        let pose = one_bone_pose("Bip01 Spine", Vec3::new(0.0, 0.0, 5.0), Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        assert_eq!(binding.pose_index, vec![Some(0)]);
    }

    #[test]
    fn bind_to_leaves_a_bone_missing_from_the_pose_as_none() {
        let one_piece = piece("mat", 1, vec![]);
        let bone_bind = bind(&["ghost_bone"], 0, 0);
        let weights = skinning(
            [
                vec![entry_floats([3.0, 4.0, 5.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![bone_bind],
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        let pose = one_bone_pose("unrelated_bone", Vec3::ONE, Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        assert_eq!(binding.pose_index, vec![None]);

        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        // Нет кости — тождество — смещение проходит как есть.
        assert_eq!(deformed.piece(0)[0], Vec3::new(3.0, 4.0, 5.0));
    }


    /// `material` и `uvs` проверяет только этот тест; компоненты UV все различны и ненулевые, чтобы не
    /// проскочили перестановка и обнуление.
    #[test]
    fn mesh_pieces_carry_the_source_material_name_and_per_vertex_uvs_in_order() {
        let uvs = [[0.25, 0.75], [1.0, 0.0]];
        let source_piece = piece_with_uvs("bigratskinn_shad", &uvs);
        let binds = vec![bind(&["bone"], 0, 0), bind(&["bone"], 0, 1)];
        let weights = skinning(
            [
                vec![
                    entry_floats([0.0; 3], 1.0, 0.0),
                    entry_floats([0.0; 3], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![source_piece], weights)).expect("valid mesh");

        assert_eq!(mesh.pieces()[0].material, "bigratskinn_shad");
        assert_eq!(mesh.pieces()[0].uvs, uvs);
    }

    // Непокрытые и дублирующиеся вершины — допустимый вход (`sub_4562D0`).

    /// Непривязанная вершина — допустимый вход (нулевой аккумулятор `sub_4562D0`, см. `SkinMeshError`), не ошибка.
    #[test]
    fn an_unbound_vertex_deforms_to_the_origin_like_the_originals_zeroed_accumulator() {
        // Объявлено 2 вершины, запись одна — вершина 1 не затронута.
        let one_piece = piece("mat", 2, vec![]);
        let binds = vec![bind(&["bone"], 0, 0)];
        let weights = skinning(
            [
                vec![entry_floats([9.0, 9.0, 9.0], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert!(mesh.influences(0, 1).is_empty());

        let pose = one_bone_pose("bone", Vec3::new(9.0, 9.0, 9.0), Quat::IDENTITY);
        let binding = mesh.bind_to(&pose);
        let mut deformed = DeformedMesh::for_mesh(&mesh);
        mesh.deform(&pose, &binding, &mut deformed);
        assert_eq!(deformed.piece(0)[1], Vec3::ZERO);
    }

    /// Две записи на одну вершину: побеждает ПОСЛЕДНЯЯ (`"second"`, смещение `(2,0,0)`), не первая и не
    /// среднее — как у указателя `sub_4562D0`.
    #[test]
    fn a_duplicate_bind_target_lets_the_last_record_win() {
        let one_piece = piece("mat", 1, vec![]);
        let binds = vec![bind(&["first"], 0, 0), bind(&["second"], 0, 0)];
        let weights = skinning(
            [
                vec![
                    entry_floats([1.0, 0.0, 0.0], 1.0, 0.0),
                    entry_floats([2.0, 0.0, 0.0], 1.0, 0.0),
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds,
        );
        let mesh = SkinMesh::build(&skin(vec![one_piece], weights)).expect("valid mesh");
        assert_eq!(mesh.influences(0, 0).len(), 1);
        assert_eq!(mesh.influences(0, 0)[0].offset, Vec3::new(2.0, 0.0, 0.0));
        assert_eq!(mesh.bone_names()[mesh.influences(0, 0)[0].bone], "second");
    }


    #[test]
    fn a_bind_record_naming_zero_bones_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let mut empty_bind = bind(&[], 0, 0);
        empty_bind.bone_slots = Default::default();
        let weights = skinning([vec![], vec![], vec![], vec![], vec![]], vec![empty_bind]);
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(error, SkinMeshError::ZeroInfluenceBind { bind_index: 0 });
    }

    #[test]
    fn non_contiguous_bone_slots_are_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let mut scattered = bind(&[], 0, 0);
        scattered.bone_slots[1] = "bone".to_owned(); // slot 0 empty, slot 1 filled: not a prefix
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![scattered],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(error, SkinMeshError::NonPrefixBoneSlots { bind_index: 0 });
    }

    #[test]
    fn a_piece_index_beyond_the_piece_count_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let out_of_range = bind(&["bone"], 5, 0);
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![out_of_range],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(
            error,
            SkinMeshError::PieceIndexOutOfRange {
                bind_index: 0,
                pad0: 5,
                piece_count: 1,
            }
        );
    }

    #[test]
    fn a_vertex_index_beyond_the_pieces_vertex_count_is_an_error() {
        let one_piece = piece("mat", 1, vec![]);
        let out_of_range = bind(&["bone"], 0, 9);
        let weights = skinning(
            [
                vec![entry_floats([0.0; 3], 1.0, 0.0)],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            vec![out_of_range],
        );
        let error = SkinMesh::build(&skin(vec![one_piece], weights)).unwrap_err();
        assert_eq!(
            error,
            SkinMeshError::VertexIndexOutOfRange {
                bind_index: 0,
                piece: 0,
                pad1: 9,
                vertex_count: 1,
            }
        );
    }


    #[test]
    fn skin_logical_path_always_resolves_under_the_characters_directory() {
        assert_eq!(
            skin_logical_path("hacker_base"),
            "animations/skins/characters/hacker_base.skin"
        );
        // Even for a name that also exists as an item/weapon prop -- see the module doc.
        assert_eq!(
            skin_logical_path("beyker"),
            "animations/skins/characters/beyker.skin"
        );
    }

    #[test]
    fn clip_logical_path_keeps_a_referenced_subdirectory() {
        assert_eq!(
            clip_logical_path("ac_gs_fall"),
            "animations/anims/characters/ac_gs_fall.skel"
        );
        assert_eq!(
            clip_logical_path("dwarf/rl_st_lazy_01"),
            "animations/anims/characters/dwarf/rl_st_lazy_01.skel"
        );
    }

    /// Техника — ДРУГАЯ пара префиксов, не символьная с суффиксом: `sub_444980` читает `unk_70C3C4`/`unk_70C3B8`,
    /// не `unk_70C3A0`/`unk_70C394`. `prison_gate` есть в обоих деревьях — единственный случай, где путаница находит файл.
    #[test]
    fn the_vehicle_path_builders_never_reuse_the_character_prefixes() {
        assert_eq!(
            vehicle_skin_logical_path("police_bus_kdr"),
            "animations/skins/vehicles/police_bus_kdr.skin"
        );
        assert_eq!(
            vehicle_skin_logical_path("prison_gate"),
            "animations/skins/vehicles/prison_gate.skin"
        );
        assert_eq!(
            vehicle_clip_logical_path("drone_lazy_01"),
            "animations/anims/vehicles/drone_lazy_01.skel"
        );
        for name in ["police_bus_kdr", "prison_gate", "minibus"] {
            assert_ne!(vehicle_skin_logical_path(name), skin_logical_path(name));
            assert_ne!(vehicle_clip_logical_path(name), clip_logical_path(name));
        }
    }
}
