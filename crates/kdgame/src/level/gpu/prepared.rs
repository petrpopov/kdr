//! Сборка подготовленного уровня: `PreparedLevel::from_pieces`, слияние, `with_*`, подготовка геометрии.

use super::*;

impl PreparedLevel {
    /// Превращает нейтральные к рендеру куски в пакеты и дедуплицирует текстуры по нормализованному ключу. Одностадийное удобство: каждый draw получает ровно один [`PreparedStage`] из единственной `(texture, uv_scale, MaterialState)` на кусок (модель выбранной стадии). Вызывающим с полным многопроходным списком стадий нужен [`Self::from_multistage_pieces`].
    pub fn from_pieces<I, S, T>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        T: Into<Arc<DecodedTexture>>,
        I: IntoIterator<Item = (RenderPiece, S, T, [f32; 2], MaterialState, Floor)>,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, key, texture, uv_scale, state, floor) in pieces {
            let key = normalize_logical(key.as_ref());
            let texture: Arc<DecodedTexture> = texture.into();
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

    /// Строит полные многопроходные пакеты draw'ов: один [`PreparedDraw`] на кусок с каждой стадией, которую разрешил [`crate::level::shader::ShaderDef::stage_list`] (текстуры уже разрешены вызывающим, контракт как у [`Self::from_pieces`]). `state` даёт общие для всех стадий поля уровня материала `cull`/`surfaceparam` ([`MaterialState::cull`]/`trans`/`nonsolid`); его `blend`/`alpha_test`/`depth_*` здесь не читаются — настоящее покадровое состояние многостадийного draw'а идёт из `stage_inputs`. Каждой стадии после первой `depth_write` принудительно выключается независимо от её разрешения (§2).
    ///
    /// # Errors
    /// [`GpuError::NoTextureStage`], если в списке стадий куска нет ни одной записи [`StageTextureInput::Map`] (все настоящие вызывающие гарантируют минимум одну; два шипнутых материала со стадией 0 `$lightmap` всё равно имеют позднюю стадию `map`, `SHADER-CORPUS-CENSUS.md` §2).
    pub fn from_multistage_pieces<I, S, T>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        T: Into<Arc<DecodedTexture>>,
        I: IntoIterator<Item = (RenderPiece, MaterialState, Vec<StageInput<S, T>>, Floor)>,
        S: AsRef<str>,
    {
        Self::from_multistage_pieces_with(pieces, bounds, false)
    }

    /// [`Self::from_multistage_pieces`] с галкой YOLO «современное стекло» ([`super::modern_glass`]): `true` переписывает стадии узнанного стекла; `false` — ровно прежний путь.
    ///
    /// # Errors
    /// Те же, что у [`Self::from_multistage_pieces`].
    pub fn from_multistage_pieces_with<I, S, T>(
        pieces: I,
        bounds: Obb3,
        modern_glass: bool,
    ) -> Result<Self, GpuError>
    where
        T: Into<Arc<DecodedTexture>>,
        I: IntoIterator<Item = (RenderPiece, MaterialState, Vec<StageInput<S, T>>, Floor)>,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        // Окна с рамой без отражения: номер draw'а и ответ трассеров до правки (YOLO «современное стекло»).
        let mut bare_panes: Vec<(usize, bool)> = Vec::new();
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
                        let texture: Arc<DecodedTexture> = texture.into();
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
                // Слой на второй стадии устройства — в проход предыдущей стадии (`sub_4B36B0`).
                // Без предыдущей или к уже сложенной паре он идёт своим проходом, как раньше.
                if let Some(op) = input.fold {
                    if let Some(base) = stages
                        .last_mut()
                        .filter(|base: &&mut PreparedStage| base.second.is_none())
                    {
                        base.second = Some(SecondLayer {
                            source,
                            op,
                            blend: input.blend,
                            clamp: input.clamp,
                            uv_set: input.uv_set,
                            tcmod: input.tcmod,
                            no_mipmap: input.no_mipmap,
                        });
                        continue;
                    }
                }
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
                    uv_set: input.uv_set,
                    second: None,
                    reflection_fresnel: 0.0,
                });
            }
            // Ответ трассеров снимается ДО переписи: стекло остаётся для лучей тем же, чем было.
            let mut trace_blocks_override = None;
            if modern_glass {
                let before = state::trace_blocks(&state, &stages);
                match modern_glass::modernize(&mut stages, &textures) {
                    modern_glass::Outcome::Rewritten => trace_blocks_override = Some(before),
                    modern_glass::Outcome::NeedsReflection => {
                        bare_panes.push((draws.len(), before));
                    }
                    modern_glass::Outcome::Untouched => {}
                }
            }
            // §2: каждой стадии после первой принудительно выключается ZWRITEENABLE поверх её собственного разрешения `depthwrite`/blend.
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
                trace_blocks_override,
            });
        }
        if !bare_panes.is_empty() {
            // Отражение берётся у стёкол самого уровня: у окна остановки своей стадии отражения нет.
            let donor = modern_glass::donor_reflection(
                draws
                    .iter()
                    .flat_map(|draw: &PreparedDraw| draw.stages.iter()),
            );
            if let Some(donor) = donor {
                for (index, before) in bare_panes {
                    let draw = &mut draws[index];
                    if modern_glass::add_reflection(&mut draw.stages, &textures, &donor) {
                        draw.trace_blocks_override = Some(before);
                    }
                }
            }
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

    /// YOLO «современное стекло»: окна с рамой, которые данные нарисовали непрозрачными (`ONE ZERO` + лайтмап: legacy-путь свёрнутой пары), становятся прозрачными окнами с отражением ([`modern_glass`]). Зовётся после [`Self::merge`], когда стёкла общего пути уже переписаны и из них берётся образец отражения; без образца ничего не делает. Берутся только draw'ы без атласа лайтмапа (размещённые объекты): у стены с атласом второй набор UV нужен лайтмапу.
    pub fn modernize_opaque_panes(&mut self) {
        let Some(donor) =
            modern_glass::donor_reflection(self.draws.iter().flat_map(|draw| draw.stages.iter()))
        else {
            return;
        };
        // Профиль текстуры читает все её пиксели: на текстуру один раз.
        let mut framed: BTreeMap<usize, bool> = BTreeMap::new();
        let mut picks: Vec<usize> = Vec::new();
        for (index, draw) in self.draws.iter().enumerate() {
            let [stage] = draw.stages.as_slice() else {
                continue;
            };
            let StageSource::Texture(texture) = stage.source else {
                continue;
            };
            if !draw.folds_lightmap
                || draw.state.lightmapped
                || draw.trace_blocks_override.is_some()
                || !matches!(stage.blend, BlendMode::Opaque)
                || stage.alpha_test.is_some()
            {
                continue;
            }
            let pane = *framed.entry(texture).or_insert_with(|| {
                self.textures.get(texture).is_some_and(|window| {
                    modern_glass::is_framed_pane(&modern_glass::pane_profile(window))
                })
            });
            if pane && modern_glass::match_glass(&draw.stages, &self.textures).is_some() {
                picks.push(index);
            }
        }
        if picks.is_empty() {
            return;
        }
        let mut draws = self.draws.to_vec();
        for index in picks {
            let draw = &mut draws[index];
            let before = state::trace_blocks(&draw.state, &draw.stages);
            // Масштаб материала у legacy-стадии уже лежит в её цепочке `tcMod`, `add_reflection` её переносит.
            if modern_glass::add_reflection(&mut draw.stages, &self.textures, &donor) {
                draw.folds_lightmap = false;
                draw.trace_blocks_override = Some(before);
            }
        }
        self.draws = Arc::from(draws);
    }

    /// Прикрепляет запечённый атлас лайтмапов уровня, чтобы у стадии с [`StageSource::Lightmap`] было что сэмплировать.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`], если буфер атласа и его размеры расходятся.
    pub fn with_lightmap(mut self, atlas: DecodedTexture) -> Result<Self, GpuError> {
        validate_texture("__kdr_lightmap__", &atlas)?;
        self.lightmap = Some(Arc::new(atlas));
        Ok(self)
    }

    /// Прикрепляет расставленные ореолы уровня и материал, которым они рисуются.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`], если буфер текстуры спрайта и размеры расходятся.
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

    /// Прикрепляет расставленные системы частиц уровня и их материалы.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`], если буфер текстуры материала и размеры расходятся, или [`GpuError::ParticleMaterialReference`], если система называет материал, которого нет в `materials`.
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

    /// Прикрепляет материалы событийных эффектов ([`Self::event_particle_materials`]). Списка размещений рядом нет и быть не может — что играть, решает игровое событие, а не карта; спрайты приходят каждый кадр снаружи через [`GpuLevel::set_event_effect_sprites`]. Та же форма, что у [`Self::with_grid_materials`], по той же причине: движковое содержимое, разрешаемое один раз за загрузку.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`], если растр материала не сходится со своими размерами.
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

    /// Прикрепляет население уровня: каждый различный набор skin+материал (`kinds`, сырые
    /// ключи/байты текстур, контракт [`Self::from_pieces`]) и каждое тело (`characters`, 0-based
    /// индекс в `kinds`). Текстуры сворачиваются в [`Self::textures`]/[`Self::texture_keys`] по
    /// нормализованному ключу (общий пул с draw'ами уровня); индексы видов смещаются в
    /// [`Self::character_kinds`], как в [`Self::merge`].
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] (буфер текстуры и размеры расходятся) или любая ошибка
    /// [`Self::validate`].
    pub fn with_characters(
        self,
        kinds: Vec<CharacterKindInput>,
        mut characters: Vec<PlacedCharacterInstance>,
    ) -> Result<Self, GpuError> {
        let kind_offset = self.character_kinds.len();
        for character in &mut characters {
            character.kind += kind_offset;
            // Проп в руке — обычный вид в том же списке, ему нужно то же смещение; пропуск молча направил бы каждое вооружённое тело на чужой меш.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
        }
        self.append_population(kinds, characters)
    }

    /// Дописывает население, чьи номера видов УЖЕ в общей нумерации [`Self::character_kinds`]: `kinds` встают в конец списка (первый получает номер `character_kinds.len()`), тела ссылаются и на прежние виды, и на новые. Так скриптовый `spawnz` переиспользует вид, уже известный уровню, вместо второй копии того же `.SKIN`.
    ///
    /// Общая часть уровня не копируется: пул текстур остаётся ТЕМ ЖЕ снимком (`Arc`), если новых текстур не пришло, а при новых копируются только указатели. Проверяются только дописанное и ссылки населения — геометрия уровня проверена при его сборке и здесь не меняется.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] (буфер текстуры и размеры расходятся) или ошибка ссылок населения ([`Self::validate`]).
    pub fn append_population(
        mut self,
        kinds: Vec<CharacterKindInput>,
        characters: Vec<PlacedCharacterInstance>,
    ) -> Result<Self, GpuError> {
        let mut new_textures: Vec<Arc<DecodedTexture>> = Vec::new();
        let mut new_keys: Vec<String> = Vec::new();
        let mut texture_indices: BTreeMap<String, usize> = BTreeMap::new();
        let mut appended_kinds: Vec<CharacterKind> = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let mut materials = Vec::with_capacity(kind.materials.len());
            for material in kind.materials {
                let key = normalize_logical(&material.texture_key);
                validate_texture(&key, &material.texture)?;
                let index = match self.texture_index(&key, &texture_indices) {
                    Some(index) => index,
                    None => {
                        let index = self.textures.len() + new_textures.len();
                        texture_indices.insert(key.clone(), index);
                        new_keys.push(key);
                        new_textures.push(material.texture);
                        index
                    }
                };
                materials.push(SkinPieceMaterial {
                    texture: index,
                    blend: material.blend,
                    alpha_test: material.alpha_test,
                });
            }
            appended_kinds.push(CharacterKind {
                mesh: kind.mesh,
                materials,
            });
        }
        if !new_textures.is_empty() {
            let mut textures: Vec<Arc<DecodedTexture>> = self.textures.to_vec();
            textures.extend(new_textures);
            let mut texture_keys: Vec<String> = self.texture_keys.to_vec();
            texture_keys.extend(new_keys);
            self.textures = Arc::from(textures);
            self.texture_keys = Arc::from(texture_keys);
        }
        if !appended_kinds.is_empty() {
            let mut character_kinds: Vec<CharacterKind> = self.character_kinds.to_vec();
            character_kinds.extend(appended_kinds);
            self.character_kinds = Arc::from(character_kinds);
        }
        if !characters.is_empty() {
            let mut all_characters: Vec<PlacedCharacterInstance> = self.characters.to_vec();
            all_characters.extend(characters);
            self.characters = Arc::from(all_characters);
        }
        self.validate_population()?;
        Ok(self)
    }

    /// Номер текстуры с ключом `key`: сначала в уже лежащем пуле, потом среди дописанных этим же вызовом (`appended`).
    fn texture_index(&self, key: &str, appended: &BTreeMap<String, usize>) -> Option<usize> {
        self.texture_keys
            .iter()
            .position(|existing| existing == key)
            .or_else(|| appended.get(key).copied())
    }

    /// Прикрепляет материал `person_complex_shadow`, которым рисуются тени всех расставленных персонажей (`level/shadow_pass.rs`). В отличие от [`Self::with_characters`] своих данных на персонажа нет — все персонажи [`Self::characters`] делят ОДИН материал, индексировать и дедуплицировать нечего.
    pub fn with_character_shadows(mut self, material: ShadowMaterial) -> Self {
        self.shadow_material = Some(Arc::new(material));
        self
    }

    /// Прикрепляет четыре материала тактической гекс-накладки (`level/grid_pass.rs`). Движковое содержимое, разрешаемое один раз за загрузку, поэтому — в отличие от ореолов/частиц/населения — списка размещений рядом нет: списки гексов для рисования каждый кадр снаружи [`PreparedLevel`] подаёт `GpuLevel::update_grid_overlay`.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`], если буфер текстуры разрешённого слоя и размеры расходятся.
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

    /// Объединяет два [`PreparedLevel`] над ОДНИМИ `bounds`, дедуплицируя текстуры по уже нормализованному ключу и переотображая каждую ссылку на текстуру в draw'ах `other` в объединённое пространство индексов. Сборка уровня сводит так материалы быстрого одностадийного пути со сложением ([`Self::from_pieces`]) и материалы общего многопроходного пути ([`Self::from_multistage_pieces`]) в один рисуемый уровень (§3). Побеждают `lightmap`/`bounds` у `self`; у `other` ожидаются те же (обе половины одного уровня делят атлас и мировые габариты), но равенство не утверждается — вызывающие, строящие обе половины из одних данных уровня, естественно его обеспечивают.
    ///
    /// # Errors
    /// Любая ошибка [`Self::validate`] входа или объединённого результата.
    pub fn merge(mut self, other: Self) -> Result<Self, GpuError> {
        self.validate()?;
        other.validate()?;
        let mut textures: Vec<Arc<DecodedTexture>> = self.textures.to_vec();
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
                if let Some(SecondLayer {
                    source: StageSource::Texture(index),
                    ..
                }) = &mut stage.second
                {
                    *index = remap[*index];
                }
            }
            draws.push(draw);
        }
        self.draws = Arc::from(draws);
        self.textures = Arc::from(textures);
        self.texture_keys = Arc::from(texture_keys);
        // Ореолы — данные размещения, а не пакеты draw'ов, переотображать нечего; побеждает половина, у которой они есть. Сборка уровня прикрепляет их один раз после слияния, поэтому на практике их несёт не более одной стороны.
        if self.halos.is_empty() && !other.halos.is_empty() {
            self.halos = other.halos;
            self.halo_material = other.halo_material;
        }
        // Частицы — тоже данные размещения, а индексы их материалов указывают в СОБСТВЕННЫЙ список материалов, а не в `textures`: то же правило «побеждает половина, у которой есть»; склейка обоих списков потребовала бы переотображения индексов.
        if self.particles.is_empty() && !other.particles.is_empty() {
            self.particles = other.particles;
            self.particle_materials = other.particle_materials;
        }
        // Население — тоже данные размещения, но в отличие от ореолов/частиц тел может быть МНОГО в каждой половине (разрешение спавна каждого фрагмента уровня), поэтому населения обеих половин объединяются, а не «побеждает та, у которой есть». Индексы видов указывают в `textures` транзитивно (через список материалов вида), поэтому виды `other` получают ТОТ ЖЕ `remap` текстур, что draw'ы `other` выше, а персонажи `other` — смещение своего `kind` на число видов, уже бывших у `self`.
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
            // Как в `with_characters`: проп в руке индексирует тот же список видов.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
            characters.push(character);
        }
        self.characters = Arc::from(characters);
        // Материал тени общий для уровня и всех персонажей независимо от половины, которая их расставила (довод модуля для `with_character_shadows`), поэтому то же правило «побеждает сторона, у которой есть», что у ореолов/частиц: данных по сторонам для объединения нет, только один материал.
        if self.shadow_material.is_none() && other.shadow_material.is_some() {
            self.shadow_material = other.shadow_material;
        }
        // Материалы гекс-накладки — движковые, как материал тени выше: побеждает половина, уже разрешившая их, потому что сборка уровня прикрепляет их один раз (загрузка в `level/scene.rs`), и на практике их несёт не более одной стороны.
        if self.grid_materials.is_empty() && !other.grid_materials.is_empty() {
            self.grid_materials = other.grid_materials;
        }
        // Материалы событийных эффектов — тоже движковое содержимое, правило то же.
        if self.event_particle_materials.is_empty() && !other.event_particle_materials.is_empty() {
            self.event_particle_materials = other.event_particle_materials;
        }
        self.validate()?;
        Ok(self)
    }
}

/// Геометрическая половина подготовки draw'а, общая для [`PreparedLevel::from_pieces`] (через [`prepare_draw`]) и [`PreparedLevel::from_multistage_pieces`]: всё, что не зависит от того, в какие стадии разрешается материал.
pub(super) struct PreparedGeometry {
    pub(super) name: String,
    pub(super) vertices: Vec<GpuVertex>,
    pub(super) indices: Vec<u32>,
    pub(super) model: [f32; 16],
    pub(super) centroid: [f32; 3],
    pub(super) polarity: FrontFacePolarity,
}

/// Цепочка `tcMod` унаследованной стадии из её произведения масштабов: пусто при `[1, 1]`.
fn scale_chain(uv_scale: [f32; 2]) -> Vec<TcModEntry> {
    if uv_scale == [1.0, 1.0] {
        Vec::new()
    } else {
        vec![TcModEntry::Scale { scale_uv: uv_scale }]
    }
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
            // Вывод ревью: было жёстко `false` (повтор), и `clampmap` молча терялся у каждого материала унаследованного пути — включая каждый одностадийный `clampmap` (все 48 шипнутых граней skybox, `level/skybox.rs`), которые не доходят до исключения `clampmap` у `StageList::folds_to_lightmap_pair` (предикат идёт только по двухстадийной последовательности). Теперь `MaterialState::clamp` несёт собственное разрешение выбранной стадии.
            clamp: state.clamp,
            // `ShaderDef::base_material`/`selected_base_stage` никогда не выбирает стадию `tcGen reflection` (`ShaderStage::base_material`/`base_score` отвергают её прямо), поэтому единственная стадия унаследованного одностадийного пути — не отражение.
            reflection: false,
            no_mipmap: state.no_mipmap,
            // Разбор планов материалов в `scene.rs` ведёт через унаследованный путь только стадию без динамического состояния ([`super::shader::RenderStage::has_dynamic_state`]), поэтому здесь всегда умолчания «без анимации».
            rgb_gen: RgbGen::None,
            alpha_gen: AlphaGen::None,
            // У такой стадии из `tcMod` бывают лишь `scale`: их произведение и есть цепочка — масштабы вокруг одного центра перемножаются ({ДИЗ sub_4B3C80}, тип 2).
            tcmod: scale_chain(uv_scale),
            zbias: None,
            uv_set: StageUvSet::Surface,
            second: None,
            reflection_fresnel: 0.0,
        }],
        folds_lightmap: true,
        polarity: geometry.polarity,
        trace_blocks_override: None,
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
    // Голосуется один раз здесь, но НЕ в локальном пространстве: сохранённые нормали расставленных объектов лежат в мировых осях (повёрнуты тем же `model`, что и размещение), а позиции — локальные. Замер по police_dept/h_house/cityhall: в локальном пространстве повёрнутые куски рассыпались на Reversed/Ambiguous (скалярное произведение ≈ 0, знак — шум), а после `model` ВСЕ куски без исключения совпадают с basis. Прежние «14% Reversed» были артефактом пространства, а не ошибкой авторов; одиночный квадрат фасада (стойки `CompCase`, картотека) получал не ту лицевую сторону и пропадал со стороны комнаты. Для `general/basis` (`Floor::Numbered`) `model` — единичная, голос не меняется; ею гейтят применение `effective_cull`/`effective_front_face` — только `Floor::Unassigned`.
    let world_positions: Vec<vis::algebra::Point3> = {
        let matrix = glam::Mat4::from_cols_array(&model);
        piece
            .positions
            .iter()
            .map(|position| {
                vis::algebra::Point3(
                    matrix
                        .transform_point3(glam::Vec3::from(position.0))
                        .to_array(),
                )
            })
            .collect()
    };
    // {ДАН} Не у всех карт: динамические объекты карт «Власти Закона» (`hide_fact`, повёрнутые шкафы `DynObj_*`) хранят нормали в осях ОБЪЕКТА, как `.bsp` 1.8 (`bsp.rs` поворачивает их при чтении, у `.mllev` признака нет). Замер `examples/probe_winding.rs`: на hide_fact 15 кусков голосуют `Reversed`/`Ambiguous` после `model` и чисто `MatchesBasis` в осях объекта; на police_dept/cityhall/china_town ремастера таких нет. Куску, не сошедшемуся в мировых осях, верим голосу в осях объекта, если тот чист.
    let polarity = match vote_front_face_polarity(&world_positions, &piece.normals, &piece.indices)
    {
        FrontFacePolarity::MatchesBasis => FrontFacePolarity::MatchesBasis,
        world => match vote_front_face_polarity(&piece.positions, &piece.normals, &piece.indices) {
            FrontFacePolarity::Ambiguous => world,
            local => local,
        },
    };
    // Центроид в локальном пространстве (среднее позиций вершин) до `model`. У куска без вершин усреднять нечего — откат на начало координат; и в отличие от непустого куска с плохим индексом он НЕ отвергается ниже: ноль индексов тривиально удовлетворяет и проверке кратности 3, и проверке индексов в диапазоне, так что пустой кусок доходит до настоящего (вырожденного, с нулём индексов) draw'а с центроидом в начале координат. На практике безвредно — пустой кусок ничего не рисует — но откат достижим, а не только защитен.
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
        // Нет/короткий канал TexCoord2 — запасной нулевой UV, чтобы нетекстурированная статика всё равно рисовалась (базовый/шахматный тексель материала), а не обрывала весь уровень; лишние UV сверх числа вершин игнорируются. Начало V файла — ЛЕВЫЙ ВЕРХ, как порядок строк декодированной текстуры, поэтому V проходит как есть. Замер на шипнутом корпусе: у почти вертикальных граней вершина выше в мире несёт МЕНЬШИЙ V на 5135 из 5215 граней `h_house` (4362/4496 `cityhall`, 7068/8065 `china_town`); оба набора UV выходят из одной 44-байтовой записи вершины и согласны. Раньше порт переворачивал V здесь и выглядел верно лишь потому, что одновременно рисовал мир зеркально по Z (ошибка порядка компонент кватерниона); ошибки гасили друг друга, исправление ориентации мира оставило переворот без компенсации и перевернуло каждую вывеску.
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
        // Нет/короткий канал Normal3 — фиксированная нормаль «вверх», а не нулевой вектор, от которого `normalize` в `reflection.wgsl` дал бы NaN. И `general/basis`, и каждый шипнутый кусок `MASCEV04` несут её для каждой вершины всего корпуса из 32 карт (замер — `GpuVertex::normal`), поэтому откат защитный, шипнутые данные его не задевают.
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
