use super::*;
use crate::level::assets::MipLevel;
use vis::algebra::{Matrix3, Point2, Point3};

// --- `KDR_DEBUG_LIGHTMAP_ONLY` parsing. Pure, so it needs no device and no environment: the
// env read itself is one `match` in `from_env`. ---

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
    // The shaders compute `base * light * 2`. `Raw`'s 0.5 base is the overbright's neutral
    // point, so the diagnostic shows the atlas texel verbatim; `Overbright`'s 1.0 shows `2 *
    // light`, the term a white surface actually receives. `Off` must stay negative, the
    // sentinel every shader tests against.
    assert_eq!(LightmapDebug::Raw.base_override() * 2.0, 1.0);
    assert_eq!(LightmapDebug::Overbright.base_override(), 1.0);
    assert!(LightmapDebug::Off.base_override() < 0.0);
}

// --- Review finding: `mip_level_count` had no bound against what wgpu accepts for a given
// texture's own dimensions (`bounded_mip_level_count`'s own doc comment). These are pure,
// GPU-device-independent checks of that bound; `tests/gpu_smoke.rs`'s
// `a_shipped_mip_chain_deeper_than_the_texture_supports_is_truncated_not_panicked_on` exercises
// the same fix end to end through a real `wgpu::Device`. ---

#[test]
fn bounded_mip_level_count_passes_through_a_request_within_range() {
    // A 512x512 base's own full chain is exactly 10 levels (512, 256, ..., 1): 9 extra levels
    // requested, 9 extra levels used, no diagnostic.
    let (count, diagnostic) = bounded_mip_level_count(512, 512, 9).unwrap();
    assert_eq!(count, 10);
    assert!(diagnostic.is_none());
}

#[test]
fn bounded_mip_level_count_truncates_an_over_declared_dds_style_chain() {
    // The finding's own failing case: a 512x512 base whose shipped chain over-declares to 15
    // total levels (14 extra) -- only 10 are valid for these dimensions.
    let (count, diagnostic) = bounded_mip_level_count(512, 512, 14).unwrap();
    assert_eq!(count, 10);
    assert!(diagnostic.is_some());
}

#[test]
fn bounded_mip_level_count_uses_the_larger_dimension_and_a_single_level_at_1x1() {
    // Non-square: bounded by the LARGER side, since wgpu requires shrinking on the larger axis
    // to eventually reach the point both sides hit 1.
    let (count, _) = bounded_mip_level_count(4, 1024, 20).unwrap();
    assert_eq!(count, 11);
    // A 1x1 base has exactly one valid level; any requested extra level is truncated away.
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

// --- Review finding: `a_shipped_mip_chain_is_preferred_over_a_generated_one_and_uploads_
// without_validation_errors` (`tests/gpu_smoke.rs`) only asserted "something rendered" and
// "no wgpu validation error" -- both hold identically whether `mip_upload_levels` actually
// preferred the shipped chain or (regressed to) always generating one, since a generated chain
// from a uniform-colour base renders and validates just as cleanly. These are direct,
// GPU-device-independent checks of what `mip_upload_levels` returns in each of its three cases.
// ---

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
    // A uniform-colour base's box-filtered mean is that same colour again, so this also
    // confirms this is a GENERATED level (not, say, an empty/placeholder one): a shipped level
    // in the paired "prefers shipped" test above is a different value (100/50) precisely so the
    // two cases cannot be confused by a reader comparing them.
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4]).unwrap();
    assert!(texture.shipped_mips.is_empty());
    let levels = mip_upload_levels(&texture, false);
    // 4x4 -> 2x2, and there it stops: the original's `dwMipMapCount` is
    // `ceil(log2(min(w, h)))` counting the base (`sub_4BF530` @ `0x4BF530`), so a 1x1 level is
    // never created.
    assert_eq!(levels.len(), 1);
    assert_eq!((levels[0].width, levels[0].height), (2, 2));
    assert!(levels[0].rgba.iter().all(|byte| *byte == 200));
}

/// The generated chain halves by rounding UP (the original's `sub_4F5870` @ `0x4F5870`) while
/// wgpu defines mip level N as `max(1, base >> N)`. For a power-of-two texture the two agree
/// and the whole chain uploads; for a non-power-of-two one they diverge immediately, and
/// `mip_upload_levels` must stop rather than hand `write_texture` an extent wgpu rejects
/// (which reaches the uncaptured-error handler and panics the process on the production path).
#[test]
fn a_generated_chain_stops_where_it_would_stop_agreeing_with_wgpus_mip_sizes() {
    let power_of_two = DecodedTexture::new(16, 8, vec![200u8; 16 * 8 * 4]).unwrap();
    let levels = mip_upload_levels(&power_of_two, false);
    let sizes: Vec<(u32, u32)> = levels.iter().map(|l| (l.width, l.height)).collect();
    // `min(16, 8) = 8`, so the original's count is `ceil(log2 8) = 3` levels with the base:
    // 16x8, 8x4, 4x2. The chain bottoms out when the SHORTER side reaches 2.
    assert_eq!(sizes, vec![(8, 4), (4, 2)]);
    for (index, (width, height)) in sizes.iter().enumerate() {
        let shift = index as u32 + 1;
        assert_eq!(*width, (16u32 >> shift).max(1));
        assert_eq!(*height, (8u32 >> shift).max(1));
    }
    // 5x3: the generator's first level is 3x2, wgpu's level 1 is 2x1 -- nothing is uploaded
    // beyond the base.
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

/// Particles ride through `merge` the way halos do -- they are placement data, not draws --
/// and a material index with nothing behind it is refused instead of becoming an out-of-bounds
/// index in the pass that will read these.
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
                texture: DecodedTexture::checkerboard(),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        )
        .expect("a system pointing at a present material is valid");

    // Either way round: the half carrying them wins, since level assembly attaches them once.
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

// --- M4.7 review: the whole population (`with_characters`/`merge`/`validate`) had zero unit
// tests of its own -- `PreparedLevel::with_characters`'s dedup, `merge`'s kind/texture
// remapping, and all four `GpuError` variants a bad `CharacterKind`/`PlacedCharacterInstance`
// can trigger were exercised only by whichever real shipped level happened to be well-formed.
// These need no `wgpu::Device` (every one of these methods is CPU-only), so they run exactly
// like the particle tests above them. ---

/// A tiny [`SkinMesh`] with `piece_count` pieces, each with zero vertices and zero bind
/// records -- valid input (`SkinMesh::build`'s own doc: an unbound vertex, and here a piece
/// with none at all, is not an error), and everything these tests need: a real
/// `mesh.pieces().len()` to check a [`CharacterKind`]'s material count against.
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

/// A one-clip pool with a zero-bone `.SKEL` -- nothing in `PreparedLevel`'s own methods ever
/// samples a clip, so this only needs to be non-empty and valid to construct.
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
        // Empty: nothing in `PreparedLevel`'s own methods reads it either (`tiny_clip_pool`'s
        // own doc), and `EmptyClipPool` is only ever checked against `clip_pool`
        // (`lazy_clip_pool`'s own doc: empty is a legitimate state, not an error).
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
                texture: DecodedTexture::checkerboard(),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
        CharacterKindInput {
            mesh: tiny_skin_mesh(1),
            // Same normalized texture key as the first kind (mirrors the module doc's
            // `hacker_head_shad`/`hacker_eye_shad` case) -- both must resolve to the SAME
            // `textures` index, not two copies of the same bytes.
            materials: vec![CharacterKindMaterialInput {
                texture_key: "Characters/Head.tga".to_owned(),
                texture: DecodedTexture::checkerboard(),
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

/// Review (GPU-memory regression, `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry correction):
/// `GpuLevel::create`'s texture-upload loop only skips a pool entry's full GPU upload when
/// NOTHING in `sampled_by_draws` names it -- this pins the pure helper that decision is built
/// on, independent of any `wgpu::Device`. One ordinary draw samples texture 0
/// (`"wall.tga"`); a character kind's one material names a DIFFERENT texture (`"skin.tga"`)
/// that no draw ever samples, in miniature the same shape `h_house`'s real 34 unsampled
/// entries have.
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
                texture: DecodedTexture::checkerboard(),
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

/// A held prop (M4 phase B) is an ordinary entry of the SAME `character_kinds` list, so
/// [`PreparedLevel::with_characters`] must offset `held_kind` exactly the way it offsets
/// `kind`. Mutation coverage: dropping the `held_kind` offset leaves the second half's armed
/// body pointing at the FIRST half's kind 0 -- a real weapon mesh, just the wrong one, which no
/// existing count- or validity-based assertion can see.
#[test]
fn with_characters_offsets_held_kind_the_same_way_it_offsets_kind() {
    let kind_input = |key: &str| CharacterKindInput {
        mesh: tiny_skin_mesh(1),
        materials: vec![CharacterKindMaterialInput {
            texture_key: key.to_owned(),
            texture: DecodedTexture::checkerboard(),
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

/// `validate` rejects a `held_kind` past the end of the kind list, for the same reason it
/// rejects an out-of-range `kind`: struct-update syntax and `merge` can both produce one, and
/// it would be an out-of-bounds index inside `SkinPass` rather than a diagnosable error.
#[test]
fn validate_rejects_a_held_kind_index_nothing_backs() {
    let error = empty_prepared_level()
        .with_characters(
            vec![CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "body.tga".to_owned(),
                    texture: DecodedTexture::checkerboard(),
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
                    texture: DecodedTexture::checkerboard(),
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
                // Same normalized key as `left`'s one kind -- `merge` must remap this into the
                // SAME combined texture index as `left`'s, not a second copy.
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "shared.tga".to_owned(),
                    texture: DecodedTexture::checkerboard(),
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
    // Two mesh pieces, only one material -- `with_characters`/`load_population` always build
    // these parallel; only a hand-assembled (or `merge`-derived) mismatch can produce this.
    prepared.character_kinds = Arc::from(vec![CharacterKind {
        mesh: tiny_skin_mesh(2),
        materials: vec![SkinPieceMaterial {
            texture: 0,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }]);
    prepared.textures = Arc::from(vec![DecodedTexture::checkerboard()]);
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
            // `prepared.textures` is empty -- index 0 names nothing.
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
    // `prepared.character_kinds` is empty -- kind index 0 names nothing.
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

/// Mutation coverage (M4.7 review, part 5(d) of the follow-up task): `render` used to submit
/// opaque -> population -> transparent as three separate inline blocks, and a mutation moving
/// the population block after the transparent one (reintroducing the M4.5 "a body always wins
/// against a window pane" bug) left every existing test green -- nothing exercised the ORDER,
/// only individual pass outputs. `render` now drives this literal array, so this is a direct,
/// GPU-device-free check of the real submission order rather than a pixel-level capture.
#[test]
fn submission_order_draws_the_population_between_the_opaque_and_transparent_buckets() {
    assert_eq!(
        SUBMISSION_ORDER,
        [
            SubmissionGroup::Opaque,
            SubmissionGroup::Population,
            SubmissionGroup::Transparent,
        ]
    );
}

#[test]
fn validate_texture_accepts_shipped_mips_that_repeat_1x1_past_the_natural_chain_depth() {
    // The exact shape an over-declared DDS `dwMipMapCount` produces (dds.rs floors every
    // dimension at 1 rather than stopping the chain): this is legitimate per-mip data and must
    // NOT be rejected by `validate_texture` -- only `bounded_mip_level_count` (a separate,
    // narrower fix) truncates how many of these actually get uploaded.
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

// --- `gamma_ramp` (recon `LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0`): hand-computed
// against the recovered formula `pow(x, 1/gamma)`, dropping the original's `-1/65535` LUT bias
// (documented divergence, see `gamma_ramp`'s own doc comment). Every expected value below is
// computed from that formula by hand, not copied from the implementation. ---

#[test]
fn gamma_ramp_is_an_exact_identity_at_gamma_one() {
    // exponent = 1/1.0 = 1.0, so pow(x, 1.0) == x for every x -- exact, not approximate,
    // because this implementation drops the original LUT's `-1/65535` bias (see doc comment).
    for x in [0.0_f32, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
        assert_eq!(gamma_ramp(x, 1.0), x);
    }
}

#[test]
fn gamma_ramp_default_0_8_darkens_midtones_not_brightens() {
    // Default `system.video.gamma = 0.8` (sub_48FFC0("system.video.gamma", 1061997773)).
    // exponent = 1/0.8 = 1.25. At x=0.5: 0.5^1.25 = exp(1.25 * ln(0.5)) = exp(-0.8664..) =
    // 0.42045..., which is LESS than 0.5 -- the default curve darkens midtones, the opposite
    // of a naive `x^gamma` (gamma<1 brightens) reading of the recon summary. This is the one
    // fact the task explicitly required verifying from the raw disassembly rather than
    // reasoning about it, since getting the sign wrong makes the "too dark" symptom worse.
    let got = gamma_ramp(0.5, 0.8);
    let expected = 0.5_f32.powf(1.0 / 0.8);
    assert!((got - expected).abs() < 1e-6);
    assert!(expected < 0.5, "expected darkening, got {expected}");
}

#[test]
fn gamma_ramp_matches_hand_computed_values_at_both_clamp_bounds() {
    // GAMMA_MIN = 0.5 -> exponent = 1/0.5 = 2.0 -> pow(x, 2.0) = x*x. At x=0.5: 0.25.
    assert!((gamma_ramp(0.5, 0.5) - 0.25).abs() < 1e-6);
    // GAMMA_MAX = 6.0 -> exponent = 1/6.0 ~= 0.16667. At x=0.5:
    // 0.5^(1/6) = exp((1/6) * ln(0.5)) = exp(-0.115524..) = 0.890899...
    let got = gamma_ramp(0.5, 6.0);
    let expected = 0.890_899_5_f32;
    assert!(
        (got - expected).abs() < 1e-5,
        "got {got}, expected {expected}"
    );
}

#[test]
fn gamma_ramp_endpoints_are_fixed_for_every_gamma() {
    // pow(0, anything positive) == 0 and pow(1, anything) == 1 -- both channel endpoints are
    // gamma-invariant, so black stays black and white stays white at every exponent.
    for gamma in [0.5_f32, 0.8, 1.0, 2.0, 6.0] {
        assert_eq!(gamma_ramp(0.0, gamma), 0.0);
        assert_eq!(gamma_ramp(1.0, gamma), 1.0);
    }
}
