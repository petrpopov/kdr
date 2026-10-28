use super::*;
use crate::level::assets::MipLevel;
use vis::algebra::{Matrix3, Point2, Point3};

// Разбор `KDR_DEBUG_LIGHTMAP_ONLY`: чистый, без устройства и окружения (чтение env — один `match` в `from_env`).

#[test]
fn lightmap_debug_parses_its_env_spellings() {
    assert_eq!(LightmapDebug::from_value(""), LightmapDebug::Off);
    assert_eq!(LightmapDebug::from_value("0"), LightmapDebug::Off);
    assert_eq!(LightmapDebug::from_value("off"), LightmapDebug::Off);
    assert_eq!(LightmapDebug::from_value(" RAW "), LightmapDebug::Raw);
    assert_eq!(LightmapDebug::from_value("1"), LightmapDebug::Overbright);
    assert_eq!(LightmapDebug::from_value("yes"), LightmapDebug::Overbright);
}

#[test]
fn lightmap_debug_raw_cancels_the_overbright_exactly() {
    // Шейдеры считают `base * light * 2`. База `Raw` 0.5 — нейтраль пересвета, диагностика показывает тексель атласа как есть; 1.0 у `Overbright` показывает `2 * light` — то, что реально получает белая поверхность. `Off` обязан оставаться отрицательным: это сентинель, который проверяет каждый шейдер.
    assert_eq!(LightmapDebug::Raw.base_override() * 2.0, 1.0);
    assert_eq!(LightmapDebug::Overbright.base_override(), 1.0);
    assert!(LightmapDebug::Off.base_override() < 0.0);
}

// `mip_level_count` не был ограничен тем, что wgpu принимает для размеров конкретной текстуры (док `bounded_mip_level_count`). Здесь — чистые проверки этой границы без GPU; сквозную проверку через настоящий `wgpu::Device` даёт `a_shipped_mip_chain_deeper_than_the_texture_supports_is_truncated_not_panicked_on` в `tests/gpu_smoke.rs`.

#[test]
fn bounded_mip_level_count_passes_through_a_request_within_range() {
    // Полная цепочка базы 512×512 — ровно 10 уровней (512, 256, …, 1): запрошено 9 дополнительных, использовано 9, диагностики нет.
    let (count, diagnostic) = bounded_mip_level_count(512, 512, 9).unwrap();
    assert_eq!(count, 10);
    assert!(diagnostic.is_none());
}

#[test]
fn bounded_mip_level_count_truncates_an_over_declared_dds_style_chain() {
    // Провальный случай находки: база 512×512, чья поставочная цепочка объявляет 15 уровней (14 дополнительных), а для таких размеров допустимы только 10.
    let (count, diagnostic) = bounded_mip_level_count(512, 512, 14).unwrap();
    assert_eq!(count, 10);
    assert!(diagnostic.is_some());
}

#[test]
fn bounded_mip_level_count_uses_the_larger_dimension_and_a_single_level_at_1x1() {
    // Неквадрат: ограничивает БОЛЬШАЯ сторона, потому что wgpu требует сжимать по большей оси до момента, когда обе стороны станут 1.
    let (count, _) = bounded_mip_level_count(4, 1024, 20).unwrap();
    assert_eq!(count, 11);
    // У базы 1×1 ровно один допустимый уровень; любой запрошенный дополнительный отсекается.
    let (count, diagnostic) = bounded_mip_level_count(1, 1, 3).unwrap();
    assert_eq!(count, 1);
    assert!(diagnostic.is_some());
}

#[test]
fn validate_texture_rejects_a_shipped_mip_that_does_not_halve_from_level_zero() {
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(vec![MipLevel {
            width: 3,
            height: 3,
            rgba: vec![100u8; 3 * 3 * 4],
        }]);
    let error = validate_texture("bad-mip", &texture).unwrap_err();
    assert!(matches!(
        error,
        GpuError::InvalidMipChain {
            level: 1,
            width: 3,
            height: 3,
            expected_width: 2,
            expected_height: 2,
            ..
        }
    ));
}

// `a_shipped_mip_chain_is_preferred_over_a_generated_one_and_uploads_without_validation_errors` (`tests/gpu_smoke.rs`) проверял только «что-то нарисовалось» и «нет ошибки валидации wgpu» — оба верны независимо от того, предпочёл ли `mip_upload_levels` поставочную цепочку или (регрессией) всегда генерировал свою: сгенерированная цепочка от однотонной базы рисуется и валидируется так же чисто. Здесь — прямые проверки без GPU того, что `mip_upload_levels` возвращает в каждом из трёх случаев.

#[test]
fn mip_upload_levels_prefers_shipped_mips_over_generating_when_present() {
    let shipped = vec![
        MipLevel {
            width: 2,
            height: 2,
            rgba: vec![100u8; 2 * 2 * 4],
        },
        MipLevel {
            width: 1,
            height: 1,
            rgba: vec![50u8; 4],
        },
    ];
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(shipped.clone());
    let levels = mip_upload_levels(&texture, false);
    assert_eq!(levels.len(), shipped.len());
    for (level, expected) in levels.iter().zip(shipped.iter()) {
        assert_eq!(level.width, expected.width);
        assert_eq!(level.height, expected.height);
        assert_eq!(level.rgba, expected.rgba);
    }
}

#[test]
fn mip_upload_levels_is_empty_when_nomipmap_even_with_shipped_mips_present() {
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(vec![MipLevel {
            width: 2,
            height: 2,
            rgba: vec![100u8; 2 * 2 * 4],
        }]);
    assert!(mip_upload_levels(&texture, true).is_empty());
}

#[test]
fn mip_upload_levels_generates_a_chain_when_nothing_is_shipped() {
    // Бокс-фильтр однотонной базы даёт тот же цвет, так что это подтверждает именно СГЕНЕРИРОВАННЫЙ уровень (а не пустой/заглушку): поставочный уровень в парном тесте «предпочитает поставочный» выше — другое значение (100/50), чтобы читатель не спутал два случая.
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4]).unwrap();
    assert!(texture.shipped_mips.is_empty());
    let levels = mip_upload_levels(&texture, false);
    // 4×4 -> 2×2, и на этом конец: `dwMipMapCount` оригинала — `ceil(log2(min(w, h)))` с базовым (`sub_4BF530` @ `0x4BF530`), так что уровень 1×1 не создаётся никогда.
    assert_eq!(levels.len(), 1);
    assert_eq!((levels[0].width, levels[0].height), (2, 2));
    assert!(levels[0].rgba.iter().all(|byte| *byte == 200));
}

/// Сгенерированная цепочка делит с округлением ВВЕРХ (`sub_4F5870` @ `0x4F5870` оригинала), а wgpu определяет mip-уровень N как `max(1, base >> N)`. У текстуры со степенью двойки они сходятся и вся цепочка грузится; у не-степени расходятся сразу, и `mip_upload_levels` обязан остановиться, а не отдавать `write_texture` размер, который wgpu отвергает (он доходит до обработчика неперехваченных ошибок и валит процесс на боевом пути).
#[test]
fn a_generated_chain_stops_where_it_would_stop_agreeing_with_wgpus_mip_sizes() {
    let power_of_two = DecodedTexture::new(16, 8, vec![200u8; 16 * 8 * 4]).unwrap();
    let levels = mip_upload_levels(&power_of_two, false);
    let sizes: Vec<(u32, u32)> = levels.iter().map(|l| (l.width, l.height)).collect();
    // `min(16, 8) = 8`, так что счёт оригинала — `ceil(log2 8) = 3` уровня с базовым: 16×8, 8×4, 4×2. Цепочка кончается, когда МЕНЬШАЯ сторона дошла до 2.
    assert_eq!(sizes, vec![(8, 4), (4, 2)]);
    for (index, (width, height)) in sizes.iter().enumerate() {
        let shift = index as u32 + 1;
        assert_eq!(*width, (16u32 >> shift).max(1));
        assert_eq!(*height, (8u32 >> shift).max(1));
    }
    // 5×3: первый уровень генератора 3×2, а уровень 1 у wgpu — 2×1; сверх базового ничего не грузится.
    let odd = DecodedTexture::new(5, 3, vec![200u8; 5 * 3 * 4]).unwrap();
    assert!(mip_upload_levels(&odd, false).is_empty());
}

#[test]
fn merge_rejects_an_invalid_other_texture_reference_without_panicking() {
    let piece = RenderPiece {
        name: "merge-reference".into(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: Vec::new(),
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
    };
    let valid = PreparedLevel::from_pieces(
        [(
            piece,
            "merge-reference",
            DecodedTexture::checkerboard(),
            [1.0, 1.0],
            MaterialState::default(),
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    let mut invalid_other = valid.clone();
    std::sync::Arc::make_mut(&mut invalid_other.draws)[0].texture = 1;

    assert!(matches!(
        valid.merge(invalid_other),
        Err(GpuError::TextureReference {
            texture: 1,
            textures: 1,
            ..
        })
    ));
}

/// Частицы идут через `merge` как ореолы — это данные размещения, а не draw'ы, — а индекс материала, за которым ничего нет, отвергается, а не становится выходом за границы в проходе, который будет его читать.
#[test]
fn merge_carries_particles_and_validate_rejects_a_dangling_material() {
    let empty = PreparedLevel::from_pieces(
        Vec::<(
            RenderPiece,
            &str,
            DecodedTexture,
            [f32; 2],
            MaterialState,
            Floor,
        )>::new(),
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    let system = ParticleSystem::from_def(
        &crate::level::effect_table::EffectDef {
            class: "FireEffect".to_owned(),
            material: "fire".to_owned(),
            sound: String::new(),
            sound_moves: false,
            params: ["0.5", "2.0", "0.05", "0.05", "0.04", "1.8"]
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            param_keys: Vec::new(),
        },
        [0.0; 3],
        [0.0; 3],
        1.0,
        1,
        0.0,
    )
    .expect("the shipped small_flame row builds");
    let with_particles = empty
        .clone()
        .with_particles(
            vec![PlacedParticles {
                system_name: "small_flame".to_owned(),
                system,
                material: 0,
            }],
            vec![ParticleMaterial {
                name: "fire".to_owned(),
                texture: DecodedTexture::checkerboard().into(),
                blend: BlendMode::Opaque,
                alpha_test: None,
                stage: ParticleStage::default(),
            }],
        )
        .expect("a system pointing at a present material is valid");

    // Так или иначе: побеждает половина, которая их несёт, потому что сборка уровня прикрепляет их один раз.
    let merged = empty.clone().merge(with_particles.clone()).unwrap();
    assert_eq!(merged.particles, with_particles.particles);
    assert_eq!(merged.particle_materials, with_particles.particle_materials);

    let mut dangling = with_particles;
    dangling.particle_materials = Arc::from(Vec::new());
    assert!(matches!(
        dangling.validate(),
        Err(GpuError::ParticleMaterialReference {
            material: 0,
            materials: 0,
            ..
        })
    ));
}

// Всё население (`with_characters`/`merge`/`validate`) не имело собственных модульных тестов: дедупликация `PreparedLevel::with_characters`, переотображение видов/текстур в `merge` и все четыре варианта `GpuError` для плохого `CharacterKind`/`PlacedCharacterInstance` проверялись лишь тем, какой настоящий поставочный уровень оказывался корректным. Устройства `wgpu::Device` не нужно (все эти методы — только CPU), так что они идут так же, как тесты частиц выше.

/// Крошечный [`SkinMesh`] с `piece_count` кусками, у каждого ноль вершин и ноль записей привязки — корректный вход (док `SkinMesh::build`: непривязанная вершина и здесь кусок вовсе без них — не ошибка), и всё, что нужно этим тестам: настоящее `mesh.pieces().len()` для сверки с числом материалов [`CharacterKind`].
fn tiny_skin_mesh(piece_count: usize) -> Arc<SkinMesh> {
    let pieces = (0..piece_count)
        .map(|index| crate::model::skn2::SkinPiece {
            name: format!("piece_{index}"),
            vertices: Vec::new(),
            indices: Vec::new(),
        })
        .collect();
    let skin = crate::model::skn2::Skin {
        payload_size: 0,
        version: 0x8001,
        pieces,
        skinning: crate::model::skn2::Skinning {
            bucket_counts: [0; 5],
            block_b: [0; 5],
            aux: 0,
            weight_blocks: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            binds: Vec::new(),
        },
    };
    Arc::new(SkinMesh::build(&skin).expect("valid fixture mesh"))
}

/// Пул из одного клипа с нуль-костным `.SKEL`: методы `PreparedLevel` клип никогда не сэмплируют, так что ему достаточно быть непустым и валидным для построения.
fn tiny_clip_pool() -> Arc<[Arc<Clip>]> {
    let skel = crate::model::skel::Skel {
        version: 0,
        root: crate::model::skel::Track::default(),
        bones: Vec::new(),
    };
    Arc::from(vec![Arc::new(Clip::from_skel(skel))])
}

fn tiny_character(kind: usize) -> PlacedCharacterInstance {
    PlacedCharacterInstance {
        kind,
        clip_pool: tiny_clip_pool(),
        // Пусто: методы `PreparedLevel` его тоже не читают (док `tiny_clip_pool`), а `EmptyClipPool` проверяется только по `clip_pool` (док `lazy_clip_pool`: пусто — законное состояние, не ошибка).
        lazy_clip_pool: Arc::from(Vec::new()),
        walk_clip_pool: Arc::from(Vec::new()),
        run_clip_pool: Arc::from(Vec::new()),
        turn_clip_pool: Arc::from(Vec::new()),
        shoot_clip_pool: Arc::from(Vec::new()),
        shoot_recoil_clip_pool: Arc::from(Vec::new()),
        hurt_clip_pool: Arc::from(Vec::new()),
        fall_clip_pool: Arc::from(Vec::new()),
        death_clip_pool: Arc::from(Vec::new()),
        position: [1.0, 2.0, 3.0],
        facing_degrees: 90.0,
        rng_seed: 7,
        held_kind: None,
    }
}

fn empty_prepared_level() -> PreparedLevel {
    PreparedLevel::from_pieces(
        Vec::<(
            RenderPiece,
            &str,
            DecodedTexture,
            [f32; 2],
            MaterialState,
            Floor,
        )>::new(),
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap()
}

#[test]
fn with_characters_dedupes_a_texture_two_kinds_share_into_one_pool_slot() {
    let kinds = vec![
        CharacterKindInput {
            mesh: tiny_skin_mesh(1),
            materials: vec![CharacterKindMaterialInput {
                texture_key: "characters/head.tga".to_owned(),
                texture: Arc::new(DecodedTexture::checkerboard()),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
        CharacterKindInput {
            mesh: tiny_skin_mesh(1),
            // Тот же нормализованный ключ текстуры, что у первого вида (зеркало случая `hacker_head_shad`/`hacker_eye_shad` из дока модуля): оба обязаны разрешиться в ОДИН индекс `textures`, а не в две копии тех же байтов.
            materials: vec![CharacterKindMaterialInput {
                texture_key: "Characters/Head.tga".to_owned(),
                texture: Arc::new(DecodedTexture::checkerboard()),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
    ];
    let characters = vec![tiny_character(0), tiny_character(1)];
    let prepared = empty_prepared_level()
        .with_characters(kinds, characters)
        .expect("two kinds sharing one texture key is valid");

    assert_eq!(prepared.character_kinds.len(), 2);
    assert_eq!(prepared.characters.len(), 2);
    assert_eq!(
        prepared.textures.len(),
        1,
        "both kinds' materials name the same normalized key, so they must dedupe into one \
             pooled texture, the same pool `PreparedLevel`'s own draws share (module doc)"
    );
    assert_eq!(
        prepared.character_kinds[0].materials[0].texture,
        prepared.character_kinds[1].materials[0].texture,
        "both kinds' one material must point at the SAME texture index after dedup"
    );
}

/// Утечка GPU-памяти: цикл загрузки текстур `GpuLevel::create` пропускает полную загрузку записи пула, только когда НИЧТО в `sampled_by_draws` её не называет; тест закрепляет чистый помощник, на котором строится это решение, независимо от `wgpu::Device`. Один обычный draw сэмплирует текстуру 0 (`"wall.tga"`); единственный материал вида персонажа называет ДРУГУЮ текстуру (`"skin.tga"`), которую не сэмплирует ни один draw, — в миниатюре та же форма, что у настоящих 34 несэмплируемых записей `h_house`.
#[test]
fn texture_indices_sampled_by_draws_excludes_character_only_pool_entries() {
    let piece = RenderPiece {
        name: "wall".into(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: Vec::new(),
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
    };
    let prepared = PreparedLevel::from_pieces(
        [(
            piece,
            "wall.tga",
            DecodedTexture::checkerboard(),
            [1.0, 1.0],
            MaterialState::default(),
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap()
    .with_characters(
        vec![CharacterKindInput {
            mesh: tiny_skin_mesh(1),
            materials: vec![CharacterKindMaterialInput {
                texture_key: "skin.tga".to_owned(),
                texture: Arc::new(DecodedTexture::checkerboard()),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }],
        vec![tiny_character(0)],
    )
    .expect("a draw's own texture plus an unrelated character texture is valid");

    assert_eq!(
        prepared.textures.len(),
        2,
        "\"wall.tga\" and \"skin.tga\" are distinct keys, so both get their own pool slot"
    );
    let sampled = texture_indices_sampled_by_draws(&prepared.draws);
    assert_eq!(
        sampled,
        [0].into_iter().collect(),
        "only index 0 (\"wall.tga\", the draw's own texture) is sampled by any draw -- index \
             1 (\"skin.tga\") is a character-only pool entry no draw ever references, and must be \
             excluded so `GpuLevel::create` skips its full GPU upload"
    );
}

/// Предмет в руке — обычная запись ТОГО ЖЕ списка `character_kinds`, поэтому [`PreparedLevel::with_characters`] обязан смещать `held_kind` так же, как `kind`. Покрытие мутаций: потеря смещения `held_kind` оставляет вооружённое тело второй половины указывающим на вид 0 ПЕРВОЙ — настоящая сетка оружия, только не та, чего не видит ни одна проверка по счётчикам или валидности.
#[test]
fn with_characters_offsets_held_kind_the_same_way_it_offsets_kind() {
    let kind_input = |key: &str| CharacterKindInput {
        mesh: tiny_skin_mesh(1),
        materials: vec![CharacterKindMaterialInput {
            texture_key: key.to_owned(),
            texture: Arc::new(DecodedTexture::checkerboard()),
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    };
    let first = empty_prepared_level()
        .with_characters(
            vec![kind_input("body_a.tga"), kind_input("prop_a.tga")],
            vec![PlacedCharacterInstance {
                held_kind: Some(1),
                ..tiny_character(0)
            }],
        )
        .expect("one armed body over its own two kinds is valid");
    let both = first
        .with_characters(
            vec![kind_input("body_b.tga"), kind_input("prop_b.tga")],
            vec![PlacedCharacterInstance {
                held_kind: Some(1),
                ..tiny_character(0)
            }],
        )
        .expect("a second population attaches onto the first");

    assert_eq!(both.character_kinds.len(), 4);
    assert_eq!(both.characters[0].kind, 0);
    assert_eq!(both.characters[0].held_kind, Some(1));
    assert_eq!(both.characters[1].kind, 2);
    assert_eq!(
        both.characters[1].held_kind,
        Some(3),
        "the second call's `held_kind` names ITS OWN kind 1, which is combined kind 3"
    );
}

/// `validate` отвергает `held_kind` за концом списка видов по той же причине, что и `kind` вне диапазона: синтаксис struct-update и `merge` оба могут его породить, и это был бы выход за границы внутри `SkinPass`, а не диагностируемая ошибка.
#[test]
fn validate_rejects_a_held_kind_index_nothing_backs() {
    let error = empty_prepared_level()
        .with_characters(
            vec![CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "body.tga".to_owned(),
                    texture: Arc::new(DecodedTexture::checkerboard()),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            }],
            vec![PlacedCharacterInstance {
                held_kind: Some(7),
                ..tiny_character(0)
            }],
        )
        .expect_err("a held prop naming kind 7 of a one-kind level must not validate");
    assert_eq!(
        error,
        GpuError::CharacterKindReference {
            character: 0,
            kind: 7,
            kinds: 1,
        }
    );
}

#[test]
fn merge_combines_both_halves_populations_and_remaps_kind_and_texture_indices() {
    let left = empty_prepared_level()
        .with_characters(
            vec![CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "shared.tga".to_owned(),
                    texture: Arc::new(DecodedTexture::checkerboard()),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            }],
            vec![tiny_character(0)],
        )
        .expect("left half is valid on its own");
    let right = empty_prepared_level()
        .with_characters(
            vec![CharacterKindInput {
                // Тот же нормализованный ключ, что у единственного вида `left`: `merge` обязан переотобразить его в ТОТ ЖЕ общий индекс текстуры, что у `left`, а не во вторую копию.
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "shared.tga".to_owned(),
                    texture: Arc::new(DecodedTexture::checkerboard()),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            }],
            vec![tiny_character(0)],
        )
        .expect("right half is valid on its own");

    let merged = left.merge(right).expect("both halves merge cleanly");

    assert_eq!(
        merged.character_kinds.len(),
        2,
        "merge combines BOTH halves' populations (module doc), unlike halos/particles' \
             whichever-side-has-one-wins rule"
    );
    assert_eq!(merged.characters.len(), 2);
    assert_eq!(
        merged.characters[0].kind, 0,
        "the left half's own character kept its original kind index"
    );
    assert_eq!(
        merged.characters[1].kind, 1,
        "the right half's character's kind index is offset by the left half's kind count \
             (1), landing on the right half's own (remapped) kind entry"
    );
    assert_eq!(
        merged.textures.len(),
        1,
        "both halves' one kind names the same normalized texture key, so merge's texture \
             `remap` must fold them into one pooled entry, not two"
    );
    assert_eq!(
        merged.character_kinds[0].materials[0].texture,
        merged.character_kinds[1].materials[0].texture,
        "both kinds' material must reference the SAME (remapped) texture index post-merge"
    );
    assert!(merged.validate().is_ok());
}

#[test]
fn validate_rejects_a_character_kind_whose_material_count_disagrees_with_its_mesh() {
    let mut prepared = empty_prepared_level();
    // Два куска сетки, один материал: `with_characters`/`load_population` строят их всегда параллельно; такое рассогласование даёт только ручная (или после `merge`) сборка.
    prepared.character_kinds = Arc::from(vec![CharacterKind {
        mesh: tiny_skin_mesh(2),
        materials: vec![SkinPieceMaterial {
            texture: 0,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }]);
    prepared.textures = Arc::from(vec![Arc::new(DecodedTexture::checkerboard())]);
    prepared.texture_keys = Arc::from(vec!["checker".to_owned()]);

    assert!(matches!(
        prepared.validate(),
        Err(GpuError::CharacterKindMaterialCount {
            kind: 0,
            pieces: 2,
            materials: 1,
        })
    ));
}

#[test]
fn validate_rejects_a_character_kind_material_naming_a_missing_texture() {
    let mut prepared = empty_prepared_level();
    prepared.character_kinds = Arc::from(vec![CharacterKind {
        mesh: tiny_skin_mesh(1),
        materials: vec![SkinPieceMaterial {
            // `prepared.textures` пуст — индекс 0 ничего не называет.
            texture: 0,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }]);

    assert!(matches!(
        prepared.validate(),
        Err(GpuError::CharacterTextureReference {
            kind: 0,
            texture: 0,
            textures: 0,
        })
    ));
}

#[test]
fn validate_rejects_a_character_naming_a_missing_kind() {
    let mut prepared = empty_prepared_level();
    // `prepared.character_kinds` пуст — индекс вида 0 ничего не называет.
    prepared.characters = Arc::from(vec![tiny_character(0)]);

    assert!(matches!(
        prepared.validate(),
        Err(GpuError::CharacterKindReference {
            character: 0,
            kind: 0,
            kinds: 0,
        })
    ));
}

#[test]
fn validate_rejects_a_character_with_an_empty_clip_pool() {
    let mut prepared = empty_prepared_level();
    prepared.character_kinds = Arc::from(vec![CharacterKind {
        mesh: tiny_skin_mesh(0),
        materials: Vec::new(),
    }]);
    let mut character = tiny_character(0);
    character.clip_pool = Arc::from(Vec::<Arc<Clip>>::new());
    prepared.characters = Arc::from(vec![character]);

    assert!(matches!(
        prepared.validate(),
        Err(GpuError::EmptyClipPool { character: 0 })
    ));
}

/// Порядок отправки групп кадра ({ДИЗ 0x4034F0}): непрозрачная корзина первой, население и гекс-накладка до прозрачной корзины — тело за стеклом уже в буфере глубины, стекло ложится на накладку поверх.
#[test]
fn submission_order_draws_the_population_and_the_grid_before_the_transparent_bucket() {
    let position = |group: SubmissionGroup| {
        SUBMISSION_ORDER
            .iter()
            .position(|candidate| *candidate == group)
            .unwrap_or_else(|| panic!("{group:?} не отправляется"))
    };
    assert_eq!(
        position(SubmissionGroup::Opaque),
        0,
        "непрозрачная корзина первой"
    );
    assert!(position(SubmissionGroup::Population) < position(SubmissionGroup::Transparent));
    assert!(position(SubmissionGroup::GridOverlay) < position(SubmissionGroup::Transparent));
    assert!(position(SubmissionGroup::Population) < position(SubmissionGroup::GridOverlay));
}

#[test]
fn validate_texture_accepts_shipped_mips_that_repeat_1x1_past_the_natural_chain_depth() {
    // Точная форма, которую даёт завышенный `dwMipMapCount` в DDS (dds.rs прижимает каждый размер к 1, а не обрывает цепочку): это законные данные mip-уровня, и `validate_texture` их отвергать НЕ должен — только `bounded_mip_level_count` (отдельная, более узкая правка) усекает, сколько из них реально загружается.
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(vec![
            MipLevel {
                width: 2,
                height: 2,
                rgba: vec![150u8; 2 * 2 * 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![100u8; 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![100u8; 4],
            },
        ]);
    assert!(validate_texture("repeating-1x1", &texture).is_ok());
}

// `gamma_ramp` (`sub_4ACDA0` @ `0x4acda0`): посчитано вручную по восстановленной формуле `pow(x, 1/gamma)` без `-1/65535` смещения LUT оригинала (записанное расхождение, док `gamma_ramp`). Каждое ожидаемое значение ниже вычислено по этой формуле вручную, а не скопировано из реализации.

#[test]
fn gamma_ramp_is_an_exact_identity_at_gamma_one() {
    // Показатель 1/1.0 = 1.0, значит pow(x, 1.0) == x для любого x — точно, а не приблизительно, потому что реализация отбрасывает смещение `-1/65535` LUT оригинала.
    for x in [0.0_f32, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
        assert_eq!(gamma_ramp(x, 1.0), x);
    }
}

#[test]
fn gamma_ramp_default_0_8_darkens_midtones_not_brightens() {
    // Умолчание `system.video.gamma = 0.8` (`sub_48FFC0("system.video.gamma", 1061997773)`). Показатель 1/0.8 = 1.25. При x=0.5: 0.5^1.25 = exp(1.25 * ln(0.5)) = exp(-0.8664..) = 0.42045..., то есть МЕНЬШЕ 0.5: кривая по умолчанию затемняет средние тона — обратное наивному чтению `x^gamma` (gamma<1 осветляет). Знак пришлось проверять по сырому дизассемблеру, а не рассуждением: ошибка в нём усугубила бы симптом «слишком темно».
    let got = gamma_ramp(0.5, 0.8);
    // 0.5^1.25, посчитано вручную.
    assert!((got - 0.420_448_2).abs() < 1e-6, "got {got}");
    assert!(got < 0.5, "средние тона темнеют, получено {got}");
}

#[test]
fn gamma_ramp_matches_hand_computed_values_at_both_clamp_bounds() {
    // GAMMA_MIN = 0.5 -> показатель 1/0.5 = 2.0 -> pow(x, 2.0) = x*x. При x=0.5: 0.25.
    assert!((gamma_ramp(0.5, 0.5) - 0.25).abs() < 1e-6);
    // GAMMA_MAX = 6.0 -> показатель 1/6.0 ~= 0.16667. При x=0.5: 0.5^(1/6) = exp((1/6) * ln(0.5)) = exp(-0.115524..) = 0.890899...
    let got = gamma_ramp(0.5, 6.0);
    let expected = 0.890_899_5_f32;
    assert!(
        (got - expected).abs() < 1e-5,
        "got {got}, expected {expected}"
    );
}

#[test]
fn gamma_ramp_endpoints_are_fixed_for_every_gamma() {
    // pow(0, любое положительное) == 0 и pow(1, любое) == 1: оба конца канала инвариантны к гамме, чёрный остаётся чёрным, белый — белым при любом показателе.
    for gamma in [0.5_f32, 0.8, 1.0, 2.0, 6.0] {
        assert_eq!(gamma_ramp(0.0, gamma), 0.0);
        assert_eq!(gamma_ramp(1.0, gamma), 1.0);
    }
}

/// Нормали расставленных объектов лежат в мировых осях (повёрнуты тем же `world`, что и размещение), позиции — локальные. Голос навивки считается ПОСЛЕ `world`: в локальных осях повёрнутый квадрат фасада давал скалярное произведение ≈ 0, шумом уходил в `Reversed` и пропадал со стороны комнаты (стойки `CompCase` на police_dept). Фиксируем: тот же треугольник с тем же согласием навивки и нормали голосует `MatchesBasis` при любом повороте.
#[test]
fn polarity_is_voted_in_the_space_where_the_stored_normals_live() {
    // Треугольник в локальной плоскости XZ: правая нормаль навивки — (0,-1,0); сохранённая нормаль ему противоположна (+Y локально), после поворота на +90° вокруг Z — (-1,0,0) в мире.
    let piece = |world: [f32; 16], normal: [f32; 3]| RenderPiece {
        name: "front".into(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 0.0, 1.0]),
        ],
        normals: vec![vis::algebra::Vector3(normal); 3],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: Matrix3(world),
    };
    let identity = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let quarter_turn = [
        0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    // Третий случай — динамические объекты карт «Власти Закона» (`hide_fact`, шкафы `DynObj_*`): нормали НЕ повёрнуты, лежат в осях объекта, как у `.bsp` 1.8. В мировых осях такой кусок голосует `Reversed`/`Ambiguous`, и у повёрнутого шкафа отсекался фасад.
    for (world, normal) in [
        (identity, [0.0, 1.0, 0.0]),
        (quarter_turn, [-1.0, 0.0, 0.0]),
        (quarter_turn, [0.0, 1.0, 0.0]),
    ] {
        let prepared = PreparedLevel::from_pieces(
            [(
                piece(world, normal),
                "front.tga",
                DecodedTexture::checkerboard(),
                [1.0, 1.0],
                MaterialState::default(),
                Floor::Unassigned,
            )],
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap();
        assert_eq!(
            prepared.draws[0].polarity,
            FrontFacePolarity::MatchesBasis,
            "world {world:?}"
        );
    }
}

// Цепочка `tcMod`: матрица порта против дословной сборки `sub_4B3C80` (строчные векторы D3D, перенос в строке 2, вход `(u, v, 1, 0)`).

fn apply_port(matrix: &[f32; 16], uv: [f32; 2]) -> [f32; 2] {
    [
        matrix[0] * uv[0] + matrix[4] * uv[1] + matrix[12],
        matrix[1] * uv[0] + matrix[5] * uv[1] + matrix[13],
    ]
}

type EngineMatrix = [[f32; 4]; 4];

const ENGINE_IDENTITY: EngineMatrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// `sub_4B64C0(out, a, b)`: `out = a · b`.
fn engine_mul(a: &EngineMatrix, b: &EngineMatrix) -> EngineMatrix {
    let mut out = [[0.0_f32; 4]; 4];
    for (row, out_row) in out.iter_mut().enumerate() {
        for (col, cell) in out_row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[row][k] * b[k][col]).sum();
        }
    }
    out
}

/// Запись переноса `a4[8]`, `a4[9]` — строка 2.
fn engine_translate(u: f32, v: f32) -> EngineMatrix {
    let mut m = ENGINE_IDENTITY;
    m[2][0] = u;
    m[2][1] = v;
    m
}

/// `sub_4B3C80` дословно: накопитель `acc = acc · a4` по записям в порядке файла.
fn apply_engine(chain: &[TcModEntry], time: f32, uv: [f32; 2]) -> [f32; 2] {
    let mut acc = ENGINE_IDENTITY;
    for entry in chain {
        match *entry {
            TcModEntry::Rotate { degrees_per_second } => {
                let angle = degrees_per_second * time * std::f32::consts::PI / 180.0;
                // `sub_4B6840` — поворот вокруг Z в строчной форме D3DX: `[c s; -s c]`.
                let mut rotation = ENGINE_IDENTITY;
                rotation[0][0] = angle.cos();
                rotation[0][1] = angle.sin();
                rotation[1][0] = -angle.sin();
                rotation[1][1] = angle.cos();
                acc = engine_mul(&acc, &engine_translate(-0.5, -0.5));
                acc = engine_mul(&acc, &rotation);
                acc = engine_mul(&acc, &engine_translate(0.5, 0.5));
            }
            TcModEntry::Scale { scale_uv } => {
                let mut m = ENGINE_IDENTITY;
                m[0][0] = scale_uv[0];
                m[1][1] = scale_uv[1];
                m[2][0] = 0.5 - scale_uv[0] * 0.5;
                m[2][1] = 0.5 - scale_uv[1] * 0.5;
                acc = engine_mul(&acc, &m);
            }
            TcModEntry::Scroll { speed_uv } => {
                acc = engine_mul(
                    &acc,
                    &engine_translate(speed_uv[0] * time, speed_uv[1] * time),
                );
            }
        }
    }
    let input = [uv[0], uv[1], 1.0, 0.0];
    [
        (0..4).map(|k| input[k] * acc[k][0]).sum(),
        (0..4).map(|k| input[k] * acc[k][1]).sum(),
    ]
}

fn assert_uv_close(a: [f32; 2], b: [f32; 2]) {
    assert!(
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4,
        "{a:?} != {b:?}"
    );
}

#[test]
fn tcmod_scale_scales_around_the_uv_centre() {
    let matrix = tex_transform_matrix(
        &[TcModEntry::Scale {
            scale_uv: [2.0, 0.5],
        }],
        0.0,
    );
    assert_uv_close(apply_port(&matrix, [0.5, 0.5]), [0.5, 0.5]);
    assert_uv_close(apply_port(&matrix, [0.0, 0.0]), [-0.5, 0.25]);
    assert_uv_close(apply_port(&matrix, [1.0, 1.0]), [1.5, 0.75]);
}

#[test]
fn tcmod_chain_matches_the_engine_in_every_order() {
    let scale = TcModEntry::Scale {
        scale_uv: [3.0, 0.25],
    };
    let scroll = TcModEntry::Scroll {
        speed_uv: [0.1, -0.2],
    };
    let rotate = TcModEntry::Rotate {
        degrees_per_second: 30.0,
    };
    let chains = [
        vec![scale, scroll],
        vec![scroll, scale],
        vec![scale, rotate, scroll],
        vec![rotate, scale],
        vec![scroll, rotate, scale, scale],
    ];
    for chain in &chains {
        for time in [0.0_f32, 0.7, 3.25] {
            let matrix = tex_transform_matrix(chain, time);
            for uv in [[0.0, 0.0], [0.3, 0.9], [-1.5, 2.25]] {
                assert_uv_close(apply_port(&matrix, uv), apply_engine(chain, time, uv));
            }
        }
    }
    // Порядок важен: `scroll`, затем `scale` масштабирует и сдвиг.
    let a = apply_port(&tex_transform_matrix(&[scroll, scale], 1.0), [0.0, 0.0]);
    let b = apply_port(&tex_transform_matrix(&[scale, scroll], 1.0), [0.0, 0.0]);
    assert!((a[0] - b[0]).abs() > 0.1);
}

#[test]
fn a_scale_only_stage_has_no_per_frame_animation() {
    let mut stage = PreparedStage {
        source: StageSource::Texture(0),
        blend: BlendMode::Opaque,
        uv_scale: [4.0, 4.0],
        alpha_test: None,
        depth_write: true,
        depth_equal: false,
        clamp: false,
        reflection: false,
        no_mipmap: false,
        rgb_gen: RgbGen::None,
        alpha_gen: AlphaGen::None,
        tcmod: vec![TcModEntry::Scale {
            scale_uv: [4.0, 4.0],
        }],
        zbias: None,
        uv_set: StageUvSet::Surface,
        second: None,
        reflection_fresnel: 0.0,
    };
    assert!(!stage.has_per_frame_animation());
    // Бегущий слой на второй стадии анимирует проход, даже когда своя стадия неподвижна.
    stage.second = Some(SecondLayer {
        source: StageSource::Texture(1),
        op: SecondUnitOp::BlendTextureAlpha,
        blend: BlendMode::Opaque,
        clamp: false,
        uv_set: StageUvSet::SECOND_AS_IS,
        tcmod: vec![TcModEntry::Scroll {
            speed_uv: [0.0, 0.25],
        }],
        no_mipmap: false,
    });
    assert!(stage.has_per_frame_animation());
    assert_eq!(stage.sampled_textures().collect::<Vec<_>>(), vec![0, 1]);
    let uniform = DrawUniform::for_stage(Mat4::IDENTITY.to_cols_array(), &stage, 1.0, 2.0);
    // BLENDTEXTUREALPHA = 2, второй набор UV = 1; сдвиг слоя за 2 с — 0.5 по V.
    assert_eq!(uniform.layer_params, [2.0, 1.0, 0.0, 0.0]);
    assert!((uniform.layer_transform[13] - 0.5).abs() < 1e-6);
    stage.second = None;
    stage.tcmod.push(TcModEntry::Scroll {
        speed_uv: [0.0, 1.0],
    });
    assert!(stage.has_per_frame_animation());
}

#[test]
fn uv_set_fields_select_the_second_set_with_its_file_remap() {
    assert_eq!(
        DrawUniform::uv_set_fields(StageUvSet::Surface),
        (0.0, [1.0, 1.0, 0.0, 0.0])
    );
    assert_eq!(
        DrawUniform::uv_set_fields(StageUvSet::Second {
            scale: [2.0, 4.0],
            offset: [-0.5, -0.25],
        }),
        (1.0, [2.0, 4.0, -0.5, -0.25])
    );
}

/// Проходы одного куска рисуются друг поверх друга с `LessEqual` и без записи глубины, поэтому позиция вершины обязана выходить из каждого шейдера уровня бит в бит одинаковой: одно и то же выражение `(VP * M) * v` и `@invariant`, иначе компилятор считает её по-разному в разных конвейерах. Шейдер отражения считал `VP * (M * v)` — последний бит глубины расходился, слой отражения «дрался» с основой и мигал пятнами при малейшем движении камеры (полицейские машины hover, лимузин suburb, стёкла).
#[test]
fn every_layered_level_shader_emits_the_same_invariant_position() {
    for (name, source) in [
        ("base_texture.wgsl", include_str!("../../base_texture.wgsl")),
        ("lightmap.wgsl", include_str!("../../lightmap.wgsl")),
        (
            "stage_lightmap.wgsl",
            include_str!("../../stage_lightmap.wgsl"),
        ),
        ("reflection.wgsl", include_str!("../../reflection.wgsl")),
        ("folded_pair.wgsl", include_str!("../../folded_pair.wgsl")),
    ] {
        assert!(
            source.contains("@builtin(position) @invariant position: vec4<f32>"),
            "{name}: позиция без @invariant"
        );
        assert!(
            source.contains(
                "output.position = camera.view_projection * draw.model * vec4<f32>(input.position, 1.0);"
            ),
            "{name}: позиция считается не тем выражением, что у остальных проходов"
        );
    }
}
