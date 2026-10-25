//! Разбросанные предметы в проходе кожи: `set_scattered_items` и сборка вида.

use super::*;

impl SkinPass {
    /// Залить модели лежащих предметов этого кадра. Сцена зовёт КАЖДЫЙ кадр, поэтому первым делом — сравнение с прошлым списком: неподвижный дроп (общий случай) здесь ровно ничего не делает, перестройка буферов случается только на появление/изъятие предмета.
    ///
    /// Виды, которых ещё нет, строятся здесь же — конвейер лежит в `Self::resources`, потому что после `create` это единственное место, где у прохода ещё есть всё для новой pipeline/bind group. Геометрия предмета — `rest_vertices` вида, переведённая в мир ОДНОЙ матрицей `позиция × поворот(Z) × масштаб` — тот же приём, что у предмета в руке (`Instance::update_held`), потому что поставочные скины предметов однотонные (`Bip01 R Hand`, замер разведки).
    pub fn set_scattered_items(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kinds: &[Arc<ScatteredItemKind>],
        items: &[ScatteredItemDraw],
    ) {
        if items == self.scatter_signature {
            return;
        }
        for kind in kinds {
            let built = match self.scatter_kinds.get(&kind.key) {
                Some((existing, _)) if Arc::ptr_eq(existing, kind) => continue,
                _ => self.build_scatter_kind(device, queue, kind),
            };
            self.scatter_kinds
                .insert(kind.key.clone(), (kind.clone(), built));
        }
        // Диапазоны прежних моделей освобождаются до выдачи новых.
        self.scatter_items.clear();
        let mut scatter_items = Vec::with_capacity(items.len());
        for item in items {
            let Some((_, kind)) = self.scatter_kinds.get(&item.kind) else {
                // Вид не разрешился на стороне сцены (нет ни item_model-скина, ни What_is): предмет не рисуется, как у оригинала не рисуется предмет с негрузящимся скином. Диагностику даёт сцена, один раз на ключ.
                continue;
            };
            let Some(rest) = kind.rest.as_ref() else {
                continue;
            };
            // Обломок в полёте кувыркается по всем трём осям — полный поворот `T·Rz·Ry·Rx·S`; ненулевые тангаж/крен включают его, лежащий предмет (нули) рисуется прежней матрицей `T·Rz·S`. Порядок рысканье→тангаж→крен — тот же, что у оригинальных осколков `Rz(γ)·Ry(β)·Rx(α)` ({ДИЗ sub_4D1570} — порядок домножения трёх осевых матриц в тике стекла).
            let rotation = Mat4::from_rotation_z(item.rotation_degrees.to_radians());
            let rotation = if let Some([x, y, z]) = item.basis {
                // Летящая модель-трассер: базис готов (направление полёта), углы не участвуют.
                Mat4::from_cols(
                    Vec3::from(x).extend(0.0),
                    Vec3::from(y).extend(0.0),
                    Vec3::from(z).extend(0.0),
                    glam::Vec4::W,
                )
            } else if item.tilt_y_degrees != 0.0 || item.tilt_x_degrees != 0.0 {
                rotation
                    * Mat4::from_rotation_y(item.tilt_y_degrees.to_radians())
                    * Mat4::from_rotation_x(item.tilt_x_degrees.to_radians())
            } else {
                rotation
            };
            let matrix = Mat4::from_translation(Vec3::from(item.position))
                * rotation
                * Mat4::from_scale(Vec3::splat(item.scale));
            let mut pieces = staging_pieces(device, &mut self.arena, &kind.mesh);
            for (piece, local) in pieces.iter_mut().zip(rest) {
                piece.vertices.clear();
                for vertex in local {
                    piece.vertices.push(SkinVertex {
                        position: matrix
                            .transform_point3(Vec3::from(vertex.position))
                            .to_array(),
                        uv: vertex.uv,
                    });
                }
                self.arena.store(&piece.range, &piece.vertices);
            }
            scatter_items.push(ScatterInstance {
                kind_key: item.kind.clone(),
                pieces,
            });
        }
        self.scatter_items = scatter_items;
        self.scatter_signature = items.to_vec();
        self.arena.flush(queue);
    }

    /// Постройка GPU-ресурсов одного НОВОГО вида лежащего предмета — тот же цикл, что в [`Self::create_with_idle_pools`] для видов населения, плюс сразу построенный [`Kind::rest`] (предмет не анимируется, деформированных поз у него нет и не будет).
    pub(super) fn build_scatter_kind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kind: &ScatteredItemKind,
    ) -> Kind {
        let SkinResources {
            shader,
            pipeline_layout,
            material_layout,
            sampler,
            color_format,
            depth_format,
            gpu: _,
        } = &self.resources;
        let mut pieces = Vec::with_capacity(kind.materials.len());
        for (piece, material) in kind.mesh.pieces().iter().zip(kind.materials.iter()) {
            self.pipelines.entry(material.blend).or_insert_with(|| {
                build_pipeline(
                    device,
                    shader,
                    pipeline_layout,
                    *color_format,
                    *depth_format,
                    blend_state(pipeline_blend(material.blend)),
                )
            });
            pieces.push(KindPiece::create(
                device,
                queue,
                material_layout,
                sampler,
                piece.indices.clone(),
                piece.uvs.len(),
                &SkinMaterialSetup {
                    name: &material.name,
                    texture: material.texture.as_ref(),
                    blend: material.blend,
                    alpha_test: material.alpha_test,
                },
            ));
        }
        let mut built = Kind {
            mesh: Arc::clone(&kind.mesh),
            pieces,
            rest: None,
            reach: 0.0,
        };
        built.rest = Some(rest_vertices(&built.mesh));
        built
    }

    /// Диагностический шов: `(моделей в кадре, видов построено)` — офлайн-прогон проверяет им, что дроп дошёл до рисованного списка, а не только до реестра.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn scattered_item_stats(&self) -> (usize, usize) {
        (self.scatter_items.len(), self.scatter_kinds.len())
    }
}
