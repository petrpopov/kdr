//! Сборка подготовленного уровня: `PreparedLevel::from_pieces`, слияние, `with_*`, подготовка геометрии.

use super::*;

impl PreparedLevel {
    /// Converts renderer-neutral pieces to packets and deduplicates textures by normalized key.
    /// Single-stage convenience: every draw gets exactly one [`PreparedStage`], built from the one
    /// `(texture, uv_scale, MaterialState)` given per piece -- the M2/M2.2 selected-stage model.
    /// Callers with a full multipass stage list want [`Self::from_multistage_pieces`] instead.
    pub fn from_pieces<I, S>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        I: IntoIterator<
            Item = (
                RenderPiece,
                S,
                DecodedTexture,
                [f32; 2],
                MaterialState,
                Floor,
            ),
        >,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, key, texture, uv_scale, state, floor) in pieces {
            let key = normalize_logical(key.as_ref());
            validate_texture(&key, &texture)?;
            let texture_index = if let Some(index) = texture_indices.get(&key) {
                *index
            } else {
                let index = textures.len();
                texture_indices.insert(key.clone(), index);
                texture_keys.push(key);
                textures.push(texture);
                index
            };
            draws.push(prepare_draw(piece, texture_index, uv_scale, state, floor)?);
        }
        let prepared = Self {
            draws: Arc::from(draws),
            textures: Arc::from(textures),
            bounds,
            texture_keys: Arc::from(texture_keys),
            lightmap: None,
            halos: Arc::from(Vec::new()),
            halo_material: None,
            particles: Arc::from(Vec::new()),
            particle_materials: Arc::from(Vec::new()),
            character_kinds: Arc::from(Vec::new()),
            characters: Arc::from(Vec::new()),
            shadow_material: None,
            grid_materials: Arc::new(GridMaterials::default()),
            event_particle_materials: Arc::from(Vec::new()),
        };
        prepared.validate()?;
        Ok(prepared)
    }

    /// Builds full multipass draw packets (M2.5 design doc §1-§4): one [`PreparedDraw`] per
    /// piece, each carrying every stage a [`crate::level::shader::ShaderDef::stage_list`] resolved
    /// (already texture-resolved by the caller, same contract as [`Self::from_pieces`]). `state`
    /// supplies the material-level `cull`/`surfaceparam` fields
    /// ([`MaterialState::cull`]/`trans`/`nonsolid`) shared by every stage; its own
    /// `blend`/`alpha_test`/`depth_*` fields are not consulted here -- a multi-stage draw's real
    /// per-stage state comes from `stage_inputs` instead. Every stage after the first has its
    /// `depth_write` forced off regardless of its own resolution (design doc §2).
    ///
    /// # Errors
    /// [`GpuError::NoTextureStage`] if a piece's stage list contains no
    /// [`StageTextureInput::Map`] entry at all (every real caller guarantees at least one; the
    /// shipped corpus's two materials whose stage 0 is `$lightmap` still have a later `map` stage
    /// -- `SHADER-CORPUS-CENSUS.md` §2).
    pub fn from_multistage_pieces<I, S>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        I: IntoIterator<Item = (RenderPiece, MaterialState, Vec<StageInput<S>>, Floor)>,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, state, stage_inputs, floor) in pieces {
            let piece_name = piece.name.clone();
            let geometry = prepare_geometry(piece)?;
            let mut stages = Vec::with_capacity(stage_inputs.len());
            for input in stage_inputs {
                if !input.uv_scale.iter().all(|value| value.is_finite()) {
                    return Err(GpuError::NonFiniteUvScale {
                        piece: piece_name.clone(),
                    });
                }
                let source = match input.texture {
                    StageTextureInput::Map { key, texture } => {
                        let key = normalize_logical(key.as_ref());
                        validate_texture(&key, &texture)?;
                        let index = if let Some(index) = texture_indices.get(&key) {
                            *index
                        } else {
                            let index = textures.len();
                            texture_indices.insert(key.clone(), index);
                            texture_keys.push(key);
                            textures.push(texture);
                            index
                        };
                        StageSource::Texture(index)
                    }
                    StageTextureInput::Lightmap => StageSource::Lightmap,
                };
                stages.push(PreparedStage {
                    source,
                    blend: input.blend,
                    uv_scale: input.uv_scale,
                    alpha_test: input.alpha_test,
                    depth_write: input.depth_write,
                    depth_equal: input.depth_equal,
                    clamp: input.clamp,
                    reflection: input.reflection,
                    no_mipmap: input.no_mipmap,
                    rgb_gen: input.rgb_gen,
                    alpha_gen: input.alpha_gen,
                    tcmod: input.tcmod,
                    zbias: input.zbias,
                });
            }
            // Design doc §2: every stage after the first has ZWRITEENABLE forced off, overriding
            // whatever its own `depthwrite`/blend resolution said.
            for stage in stages.iter_mut().skip(1) {
                stage.depth_write = false;
            }
            let Some(legacy_texture) = stages.iter().find_map(|stage| match stage.source {
                StageSource::Texture(index) => Some(index),
                StageSource::Lightmap => None,
            }) else {
                return Err(GpuError::NoTextureStage { piece: piece_name });
            };
            let legacy_uv_scale = stages
                .iter()
                .find(|stage| matches!(stage.source, StageSource::Texture(_)))
                .map_or([1.0, 1.0], |stage| stage.uv_scale);
            draws.push(PreparedDraw {
                name: geometry.name,
                vertices: geometry.vertices,
                indices: geometry.indices,
                texture: legacy_texture,
                model: geometry.model,
                uv_scale: legacy_uv_scale,
                state,
                centroid: geometry.centroid,
                floor,
                stages,
                folds_lightmap: false,
                polarity: geometry.polarity,
            });
        }
        let prepared = Self {
            draws: Arc::from(draws),
            textures: Arc::from(textures),
            bounds,
            texture_keys: Arc::from(texture_keys),
            lightmap: None,
            halos: Arc::from(Vec::new()),
            halo_material: None,
            particles: Arc::from(Vec::new()),
            particle_materials: Arc::from(Vec::new()),
            character_kinds: Arc::from(Vec::new()),
            characters: Arc::from(Vec::new()),
            shadow_material: None,
            grid_materials: Arc::new(GridMaterials::default()),
            event_particle_materials: Arc::from(Vec::new()),
        };
        prepared.validate()?;
        Ok(prepared)
    }

    /// Attach the level's baked lightmap atlas, so a stage carrying [`StageSource::Lightmap`] (or,
    /// pre-M2.5, the whole level's now-retired `lightmapped` toggle) has something real to sample.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if the atlas buffer and its dimensions disagree.
    pub fn with_lightmap(mut self, atlas: DecodedTexture) -> Result<Self, GpuError> {
        validate_texture("__kdr_lightmap__", &atlas)?;
        self.lightmap = Some(Arc::new(atlas));
        Ok(self)
    }

    /// Attach the level's placed halos and the material they draw with.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if the sprite texture's buffer and dimensions disagree.
    pub fn with_halos(
        mut self,
        instances: Vec<HaloInstance>,
        material: HaloMaterial,
    ) -> Result<Self, GpuError> {
        validate_texture("__kdr_halo__", &material.texture)?;
        self.halos = Arc::from(instances);
        self.halo_material = Some(Arc::new(material));
        Ok(self)
    }

    /// Attach the level's placed particle systems and the materials they draw with.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if a material's texture buffer and dimensions disagree, or
    /// [`GpuError::ParticleMaterialReference`] if a system names a material that is not in
    /// `materials`.
    pub fn with_particles(
        mut self,
        systems: Vec<PlacedParticles>,
        materials: Vec<ParticleMaterial>,
    ) -> Result<Self, GpuError> {
        for material in &materials {
            validate_texture(
                &format!("__kdr_particle__{}", material.name),
                &material.texture,
            )?;
        }
        self.particles = Arc::from(systems);
        self.particle_materials = Arc::from(materials);
        self.validate()?;
        Ok(self)
    }

    /// Блок D: прикрепить материалы событийных эффектов ([`Self::event_particle_materials`]).
    ///
    /// Списка размещений рядом с ними нет и быть не может — что играть, решает игровое событие, а
    /// не карта; спрайты приходят каждый кадр снаружи, через
    /// [`GpuLevel::set_event_effect_sprites`]. Ровно та же форма, что у
    /// [`Self::with_grid_materials`], и по той же причине: движковое содержимое, разрешаемое один
    /// раз за загрузку.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] если растр материала не сходится со своими размерами.
    pub fn with_event_particle_materials(
        mut self,
        materials: Vec<ParticleMaterial>,
    ) -> Result<Self, GpuError> {
        for material in &materials {
            validate_texture(
                &format!("__kdr_event_particle__{}", material.name),
                &material.texture,
            )?;
        }
        self.event_particle_materials = Arc::from(materials);
        Ok(self)
    }

    /// Attach the level's whole population: every distinct skin+material set
    /// (`kinds`, caller-supplied with raw texture keys/bytes still to be deduplicated -- same
    /// contract as [`Self::from_pieces`]'s per-piece texture input) plus every placed body
    /// (`characters`, each naming a 0-based index into `kinds`).
    ///
    /// Textures are folded into [`Self::textures`]/[`Self::texture_keys`] by normalized key, the
    /// SAME pool the level's own draws dedupe into -- several bodies sharing a skin, and a skin
    /// whose own pieces reuse one texture file, both collapse to one stored copy this way. Kind
    /// indices in `characters` are relative to `kinds` and get offset into the combined
    /// [`Self::character_kinds`] here, exactly like [`Self::merge`] does when combining two
    /// halves that both already carry a population.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if a material's texture buffer and dimensions disagree, or any
    /// [`Self::validate`] error from the combined result (a kind/mesh piece-count mismatch, a
    /// dangling kind or texture reference, or an empty clip pool).
    pub fn with_characters(
        mut self,
        kinds: Vec<CharacterKindInput>,
        characters: Vec<PlacedCharacterInstance>,
    ) -> Result<Self, GpuError> {
        let kind_offset = self.character_kinds.len();
        let mut textures: Vec<DecodedTexture> = self.textures.to_vec();
        let mut texture_keys: Vec<String> = self.texture_keys.to_vec();
        let mut texture_indices: BTreeMap<String, usize> = texture_keys
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        let mut character_kinds: Vec<CharacterKind> = self.character_kinds.to_vec();
        for kind in kinds {
            let mut materials = Vec::with_capacity(kind.materials.len());
            for material in kind.materials {
                let key = normalize_logical(&material.texture_key);
                validate_texture(&key, &material.texture)?;
                let index = *texture_indices.entry(key.clone()).or_insert_with(|| {
                    let index = textures.len();
                    texture_keys.push(key);
                    textures.push(material.texture);
                    index
                });
                materials.push(SkinPieceMaterial {
                    texture: index,
                    blend: material.blend,
                    alpha_test: material.alpha_test,
                });
            }
            character_kinds.push(CharacterKind {
                mesh: kind.mesh,
                materials,
            });
        }
        let mut all_characters: Vec<PlacedCharacterInstance> = self.characters.to_vec();
        for mut character in characters {
            character.kind += kind_offset;
            // A held prop is an ordinary kind in the same list, so it needs the same offset --
            // missing this would silently point every armed body at somebody else's mesh.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
            all_characters.push(character);
        }
        self.textures = Arc::from(textures);
        self.texture_keys = Arc::from(texture_keys);
        self.character_kinds = Arc::from(character_kinds);
        self.characters = Arc::from(all_characters);
        self.validate()?;
        Ok(self)
    }

    /// Attach the `person_complex_shadow` material every placed character's shadow draws with
    /// (`level/shadow_pass.rs`). Unlike [`Self::with_characters`] this carries no per-character
    /// data of its own -- every character in [`Self::characters`] shares this ONE material, so
    /// there is nothing here to index or deduplicate.
    pub fn with_character_shadows(mut self, material: ShadowMaterial) -> Self {
        self.shadow_material = Some(Arc::new(material));
        self
    }

    /// Attach the level's four tactical hex overlay materials (`level/grid_pass.rs`).
    /// Engine-wide content resolved once per level load, so -- unlike halos/particles/the
    /// population -- there is no placement list alongside it here; [`GpuLevel::update_grid_overlay`]
    /// is what supplies the actual hex lists to draw, every frame, from outside [`PreparedLevel`].
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if any resolved layer's texture buffer and dimensions disagree.
    pub fn with_grid_materials(mut self, materials: GridMaterials) -> Result<Self, GpuError> {
        for (label, layer) in [
            ("path", &materials.path),
            ("front", &materials.front),
            ("joint", &materials.joint),
            ("land", &materials.land),
        ] {
            if let Some(layer) = layer {
                validate_texture(&format!("__kdr_grid_{label}__"), &layer.texture)?;
            }
        }
        self.grid_materials = Arc::new(materials);
        Ok(self)
    }

    /// Combines two [`PreparedLevel`]s built over the SAME `bounds` into one, deduplicating
    /// textures by their already-normalized key and remapping every texture reference in `other`'s
    /// draws into the combined index space. Level assembly uses this to combine materials that take
    /// M2.1's folded single-stage fast path ([`Self::from_pieces`]) with materials that need the
    /// M2.5 general multipass path ([`Self::from_multistage_pieces`]) into one renderable level
    /// (design doc §3). `self`'s own `lightmap`/`bounds` win; `other`'s are expected to match (both
    /// halves of one level share the same atlas and world bounds) but are not asserted equal here --
    /// callers that build both halves from the same level data naturally satisfy this.
    ///
    /// # Errors
    /// Any [`Self::validate`] error from either input or the combined result.
    pub fn merge(mut self, other: Self) -> Result<Self, GpuError> {
        self.validate()?;
        other.validate()?;
        let mut textures: Vec<DecodedTexture> = self.textures.to_vec();
        let mut texture_keys: Vec<String> = self.texture_keys.to_vec();
        let mut index_of: BTreeMap<String, usize> = texture_keys
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        let mut remap = Vec::with_capacity(other.textures.len());
        for (key, texture) in other.texture_keys.iter().zip(other.textures.iter()) {
            let index = *index_of.entry(key.clone()).or_insert_with(|| {
                let index = textures.len();
                texture_keys.push(key.clone());
                textures.push(texture.clone());
                index
            });
            remap.push(index);
        }
        let mut draws: Vec<PreparedDraw> = self.draws.to_vec();
        for mut draw in other.draws.iter().cloned() {
            draw.texture = remap[draw.texture];
            for stage in &mut draw.stages {
                if let StageSource::Texture(index) = &mut stage.source {
                    *index = remap[*index];
                }
            }
            draws.push(draw);
        }
        self.draws = Arc::from(draws);
        self.textures = Arc::from(textures);
        self.texture_keys = Arc::from(texture_keys);
        // Halos are placement data rather than draw packets, so there is nothing to remap; the
        // half that has them wins. Level assembly attaches them once, after merging, so in
        // practice at most one side ever carries any.
        if self.halos.is_empty() && !other.halos.is_empty() {
            self.halos = other.halos;
            self.halo_material = other.halo_material;
        }
        // Particles are placement data too, and their material indices point into their OWN
        // material list rather than into `textures`, so the same "the half that has them wins"
        // rule holds -- taking both lists together would need the indices remapped.
        if self.particles.is_empty() && !other.particles.is_empty() {
            self.particles = other.particles;
            self.particle_materials = other.particle_materials;
        }
        // The population is placement data too, but unlike halos/particles there can be
        // MANY bodies from either half (each level fragment's own spawn resolution), so both
        // halves' populations are combined rather than one "whichever side has one wins" pick.
        // Kind indices point into `textures` transitively (through each kind's own material
        // list), so `other`'s kinds need the SAME texture `remap` applied as `other`'s draws did
        // above, and `other`'s characters need their own `kind` index offset by how many kinds
        // `self` already had.
        let kind_offset = self.character_kinds.len();
        let mut character_kinds: Vec<CharacterKind> = self.character_kinds.to_vec();
        for mut kind in other.character_kinds.iter().cloned() {
            for material in &mut kind.materials {
                material.texture = remap[material.texture];
            }
            character_kinds.push(kind);
        }
        self.character_kinds = Arc::from(character_kinds);
        let mut characters: Vec<PlacedCharacterInstance> = self.characters.to_vec();
        for mut character in other.characters.iter().cloned() {
            character.kind += kind_offset;
            // Same reasoning as `with_characters`: a held prop indexes the same kind list.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
            characters.push(character);
        }
        self.characters = Arc::from(characters);
        // The shadow material is level-wide, shared by every character regardless of which half
        // placed them (module doc's own reasoning for `with_character_shadows`), so the same
        // "whichever side has one wins" rule as halos/particles applies -- there is no per-side
        // data to combine, only a single material to keep.
        if self.shadow_material.is_none() && other.shadow_material.is_some() {
            self.shadow_material = other.shadow_material;
        }
        // The grid overlay materials are engine-wide, same reasoning as the shadow material above:
        // whichever half already resolved them wins, since level assembly attaches them once
        // (`level/scene.rs`'s own load function), so in practice at most one side ever carries any.
        if self.grid_materials.is_empty() && !other.grid_materials.is_empty() {
            self.grid_materials = other.grid_materials;
        }
        // Блок D: материалы событийных эффектов — тоже движковое содержимое, и правило то же.
        if self.event_particle_materials.is_empty() && !other.event_particle_materials.is_empty() {
            self.event_particle_materials = other.event_particle_materials;
        }
        self.validate()?;
        Ok(self)
    }
}

/// Geometry-only half of draw preparation, shared by [`PreparedLevel::from_pieces`] (via
/// [`prepare_draw`]) and [`PreparedLevel::from_multistage_pieces`]: everything that does not
/// depend on which stage(s) a material resolves to.
pub(super) struct PreparedGeometry {
    pub(super) name: String,
    pub(super) vertices: Vec<GpuVertex>,
    pub(super) indices: Vec<u32>,
    pub(super) model: [f32; 16],
    pub(super) centroid: [f32; 3],
    pub(super) polarity: FrontFacePolarity,
}

pub(super) fn prepare_draw(
    piece: RenderPiece,
    texture: usize,
    uv_scale: [f32; 2],
    state: MaterialState,
    floor: Floor,
) -> Result<PreparedDraw, GpuError> {
    if !uv_scale.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteUvScale { piece: piece.name });
    }
    let geometry = prepare_geometry(piece)?;
    Ok(PreparedDraw {
        name: geometry.name,
        vertices: geometry.vertices,
        indices: geometry.indices,
        texture,
        model: geometry.model,
        uv_scale,
        state,
        centroid: geometry.centroid,
        floor,
        stages: vec![PreparedStage {
            source: StageSource::Texture(texture),
            blend: state.blend,
            uv_scale,
            alpha_test: state.alpha_test,
            depth_write: state.depth_write,
            depth_equal: state.depth_equal,
            // Review finding: this was hard-coded `false` (repeat), silently dropping
            // `clampmap` for every legacy-path material -- including every single-stage
            // `clampmap` material (e.g. all 48 shipped skybox faces, `level/skybox.rs`), none of
            // which reach `StageList::folds_to_lightmap_pair`'s own `clampmap` exclusion at all
            // (that predicate only ever runs on a two-stage sequence). `MaterialState::clamp` now
            // carries the selected stage's own resolution through.
            clamp: state.clamp,
            // `ShaderDef::base_material`/`selected_base_stage` never selects a `tcGen reflection`
            // stage (`ShaderStage::base_material`/`base_score` both reject one outright), so the
            // legacy single-stage path's one stage is never a reflection stage.
            reflection: false,
            no_mipmap: state.no_mipmap,
            // `scene.rs`'s material-plan split only ever routes a stage with no dynamic
            // state ([`super::shader::RenderStage::has_dynamic_state`]) through this legacy path,
            // so these are always the "no animation" defaults here.
            rgb_gen: RgbGen::None,
            alpha_gen: AlphaGen::None,
            tcmod: Vec::new(),
            zbias: None,
        }],
        folds_lightmap: true,
        polarity: geometry.polarity,
    })
}

pub(super) fn prepare_geometry(piece: RenderPiece) -> Result<PreparedGeometry, GpuError> {
    if !piece.indices.len().is_multiple_of(3) {
        return Err(GpuError::InvalidIndexCount {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    if piece.indices.len() > u32::MAX as usize {
        return Err(GpuError::IndexCountTooLarge {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    let model = engine_matrix3_to_glam(piece.world).to_cols_array();
    if !model.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteTransform { piece: piece.name });
    }
    // Item 1: voted once here, in the piece's own LOCAL space (positions/normals BEFORE
    // `model` is applied) -- exactly the space `SHADER-RENDER-STATE.md`'s winding measurement
    // used. Meaningless for `general/basis` geometry (`Floor::Numbered`, whose own convention is
    // already settled and left untouched), but computed uniformly for every piece since this
    // function does not see the caller's `floor` tag -- `effective_cull`/`effective_front_face`
    // are what actually gate its use to `Floor::Unassigned`.
    let polarity = vote_front_face_polarity(&piece.positions, &piece.normals, &piece.indices);
    // Local-space centroid (mean vertex position), before `model` is applied. A piece with no
    // vertices has none to average, so it falls back to the origin -- and unlike a non-empty piece
    // with a bad index, this does NOT get rejected below: zero indices trivially satisfies both the
    // multiple-of-3 check and the index-in-range check (there is nothing to be out of range), so an
    // empty piece reaches a real (degenerate, zero-index) draw with an origin centroid. Harmless in
    // practice -- an empty piece draws nothing -- but the fallback is reachable, not just defensive.
    let centroid = if piece.positions.is_empty() {
        [0.0, 0.0, 0.0]
    } else {
        let mut sum = [0.0_f32; 3];
        for position in &piece.positions {
            for (axis, value) in position.0.iter().enumerate() {
                sum[axis] += *value;
            }
        }
        let count = piece.positions.len() as f32;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    };
    let mut vertices = Vec::with_capacity(piece.positions.len());
    for (vertex, position) in piece.positions.iter().enumerate() {
        let position = position.0;
        // Missing/short TexCoord2 channels fall back to a zeroed UV so untextured static geometry
        // still renders (the material's base/checkerboard texel) instead of aborting the whole
        // level. Extra UVs beyond the vertex count are ignored. File V origin is flipped once here.
        // File V origin is TOP-left, matching the decoded texture's row order, so V passes through
        // unchanged. Measured on the shipped corpus: for near-vertical faces the vertex higher in
        // the world carries the SMALLER V on 5135 of 5215 h_house faces (4362/4496 cityhall,
        // 7068/8065 china_town). Both UV sets come out of the same 44-byte vertex record and agree.
        //
        // M2 flipped V here and looked right only because it also rendered the world mirrored on Z
        // (the quaternion component-order bug); the two errors cancelled. Fixing the world
        // orientation left this flip uncompensated and turned every sign upside down.
        //
        // A piece with no UV falls back to zeros so untextured geometry still renders.
        let uv = piece
            .tex_coords
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        let lm_uv = piece
            .lightmap_uv
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        // Missing/short Normal3 channels fall back to a fixed up-facing normal (M2.5 Task 6/§5)
        // rather than a zero vector, which would make `reflection.wgsl`'s `normalize` produce NaN.
        // Both `general/basis` and every shipped `MASCEV04` mesh piece carry one for every vertex
        // in the whole 32-map corpus (see `GpuVertex::normal`'s doc comment for the measurement),
        // so this fallback is defensive, not something shipped data exercises.
        let normal = piece
            .normals
            .get(vertex)
            .map(|normal| normal.0)
            .unwrap_or([0.0, 0.0, 1.0]);
        if !position
            .iter()
            .chain(uv.iter())
            .chain(lm_uv.iter())
            .chain(normal.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteVertex {
                piece: piece.name,
                vertex,
            });
        }
        vertices.push(GpuVertex {
            position,
            uv,
            lm_uv,
            normal,
        });
    }
    if let Some(index) = piece
        .indices
        .iter()
        .copied()
        .find(|index| *index as usize >= vertices.len())
    {
        return Err(GpuError::IndexOutOfRange {
            piece: piece.name,
            index,
            vertices: vertices.len(),
        });
    }
    Ok(PreparedGeometry {
        name: piece.name,
        vertices,
        indices: piece.indices,
        model,
        centroid,
        polarity,
    })
}
