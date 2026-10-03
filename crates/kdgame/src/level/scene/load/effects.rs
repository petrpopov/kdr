//! Загрузка уровня: эффекты, частицы, материалы сетки, тени, небо.

use crate::level::scene::*;

/// What a level's `general/floors/*/effect/*` placements resolved to. Every field is independently
/// empty-able: a map can place halos and no particles, particles and no halos, or effects this port
/// still does not draw and therefore neither.
#[derive(Default)]
pub(in crate::level::scene) struct LoadedEffects {
    pub(in crate::level::scene) halos: Vec<HaloInstance>,
    /// `None` — with [`Self::halos`] then ignored — whenever the sprite material did not resolve.
    pub(in crate::level::scene) halo_material: Option<HaloMaterial>,
    pub(in crate::level::scene) particles: Vec<PlacedParticles>,
    pub(in crate::level::scene) particle_materials: Vec<ParticleMaterial>,
    /// Блок D: материалы под СОБЫТИЙНЫЕ эффекты — разрешаются по всей таблице `3DEffects.txt`, а
    /// не по размещениям карты, потому что имя системы называет игровое событие
    /// ([`crate::level::gpu::PreparedLevel::event_particle_materials`]).
    pub(in crate::level::scene) event_particle_materials: Vec<ParticleMaterial>,
}

/// Resolves a level's `general/floors/*/effect/*` placements into halo sprites and particle
/// systems, each with the material it draws with (`recon/HALO-EFFECTS.md`, `level/particles.rs`).
///
/// Every reason a level can legitimately end up with nothing — it places no effects at all, the
/// shipped effect table is missing, a material is not in `Shaders.sys/effects.shader`, or its
/// texture will not decode — is recorded and then tolerated. None of those is a load failure; the
/// level simply renders as it did before these effects existed.
///
/// Halos and particles are resolved together because they come out of the SAME placement list and
/// the same shader file, and because the "not drawn" report has to know about both: a system this
/// pass builds must not still be reported as missing.
pub(in crate::level::scene) fn load_effects(
    assets: &Assets,
    document: &LevelDocument,
    density: f32,
    diagnostics: &mut BTreeSet<String>,
) -> LoadedEffects {
    let mut loaded = LoadedEffects::default();
    if !document.deferred_effect_placements.is_empty() {
        diagnostics.insert(format!(
            "{} effect placement(s) unreadable",
            document.deferred_effect_placements.len()
        ));
    }
    let table = match assets.effects_table_text() {
        Ok(text) => EffectTable::parse(&text),
        Err(error) => {
            diagnostics.insert(format!("no effects: {error}"));
            return loaded;
        }
    };
    // Блок D: сначала материалы событийных эффектов — они нужны КАЖДОЙ карте, в том числе тем 21
    // из 32, что не размещают ни одного статического партикля: стреляют и взрываются на всех.
    // Поэтому этот шаг стоит ДО проверки «карта не разместила эффектов» ниже.
    loaded.event_particle_materials = resolve_event_particle_materials(assets, &table, diagnostics);
    if document.effect_placements.is_empty() {
        return loaded;
    }
    let mut collection = HaloCollection::collect(&document.effect_placements, &table);
    // Built before any material is resolved so the "not drawn" report below can distinguish a
    // system this port does not model (stays reported) from one it models but could not texture
    // (dropped here, reported separately by `resolve_effect_material`).
    let candidates = collect_particle_systems(document, &table, density, diagnostics);
    let shader = (!collection.instances.is_empty() || !candidates.is_empty())
        .then(|| load_effect_shader(assets, diagnostics))
        .flatten();
    if let Some(shader) = shader {
        if !collection.instances.is_empty() {
            // Every halo system in the shipped corpus draws with the same material, asserted by the
            // corpus test; taking the first one's is therefore exact today. A future system naming a
            // different material would need a second pass, so say so rather than silently drawing it
            // with this one. Particles below are NOT treated this way: their five shipped systems
            // genuinely name five different materials.
            let materials: BTreeSet<String> = document
                .effect_placements
                .iter()
                .filter_map(|placement| table.halo_system(&placement.system))
                .map(|system| system.material)
                .collect();
            if let Some(material_name) = materials.iter().next().cloned() {
                if materials.len() > 1 {
                    diagnostics.insert(format!(
                        "halo systems ask for {} different materials {materials:?}; drawing all with {material_name:?}",
                        materials.len()
                    ));
                }
                if let Some((texture, state)) =
                    resolve_effect_material(assets, &shader, &material_name, diagnostics)
                {
                    loaded.halos = std::mem::take(&mut collection.instances);
                    loaded.halo_material = Some(HaloMaterial {
                        texture,
                        blend: state.blend,
                    });
                }
            }
        }
        resolve_particle_materials(assets, &shader, candidates, &mut loaded, diagnostics);
    }
    let not_drawn = undrawn_effect_systems(collection.unresolved, &loaded.particles);
    if !not_drawn.is_empty() {
        let placements: usize = not_drawn.values().sum();
        diagnostics.insert(format!(
            "{placements} effect placement(s) in {} system(s) not drawn: {not_drawn:?}",
            not_drawn.len()
        ));
    }
    loaded
}

/// The systems still not reaching the screen, out of those [`HaloCollection`] could not resolve.
///
/// A system this loader built as particles is drawn, so it drops out of the gap report even though
/// the halo collection — which only knows about halos — counted it. What has to stay in the report
/// is everything genuinely missing: the weapon/explosion VFX, and the `light(...)` records, which
/// are inert editor leftovers: the loader only takes a light record when the node carries a
/// property NAMED `light`, and no shipped map has one (recon `0x41E660`), so the original creates
/// nothing from them either. Skipping them IS the faithful behaviour, not a gap.
pub(in crate::level::scene) fn undrawn_effect_systems(
    unresolved: BTreeMap<String, usize>,
    particles: &[PlacedParticles],
) -> BTreeMap<String, usize> {
    let drawn: BTreeSet<&str> = particles
        .iter()
        .map(|placed| placed.system_name.as_str())
        .collect();
    unresolved
        .into_iter()
        .filter(|(system, _)| !drawn.contains(system.as_str()))
        .collect()
}

/// Builds one [`ParticleSystem`] per particle row of every placement, in placement order.
///
/// Returns them paired with their system and material names rather than already-resolved
/// materials, so the shader file is read once for the whole level instead of once per placement.
pub(in crate::level::scene) fn collect_particle_systems(
    document: &LevelDocument,
    table: &EffectTable,
    density: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<(String, String, ParticleSystem)> {
    let mut candidates = Vec::new();
    for (index, placement) in document.effect_placements.iter().enumerate() {
        for (row, def) in table.particle_effects(&placement.system).iter().enumerate() {
            // `now = 0.0`: the level clock starts at zero (`GameScene::clock_seconds`), and a
            // system's initial population is spread over its own lifetime by its constructor, so
            // nothing has to be pre-rolled here to keep it from pulsing in lockstep.
            match ParticleSystem::from_def(
                def,
                placement.position(),
                // Статические размещения одноточечные -- направление нулевое.
                [0.0; 3],
                density,
                particle_seed(index, row),
                0.0,
            ) {
                Some(system) => {
                    candidates.push((placement.system.clone(), def.material.clone(), system))
                }
                None => {
                    diagnostics.insert(format!(
                        "particle system {:?} row {row} ({}) has unusable parameters",
                        placement.system, def.class
                    ));
                }
            }
        }
    }
    candidates
}

/// Блок D: разрешает материалы под событийные эффекты — все партикль-материалы таблицы разом.
///
/// Возвращает пустой список, если файл шейдеров не читается: событийные эффекты тогда просто не
/// рисуются, как и статические, и уровень грузится по-прежнему.
///
/// ⚠️ **Свой набор диагностик, не уровневый.** Здесь спрашиваются материалы ВСЕЙ таблицы, а не то,
/// что разместила карта: ненайденный из них не говорит об уровне ничего — он говорит, что порт не
/// сможет нарисовать один класс эффектов, если такое событие вообще случится. Уровневая сводка
/// («что карта разместила и что из этого не нарисовалось») от такого шума потеряла бы смысл, а
/// каждая корпусная карта получила бы одинаковые семь строк. Итог печатается одной строкой.
pub(in crate::level::scene) fn resolve_event_particle_materials(
    assets: &Assets,
    table: &EffectTable,
    level_diagnostics: &mut BTreeSet<String>,
) -> Vec<ParticleMaterial> {
    let names = table.particle_materials();
    if names.is_empty() {
        return Vec::new();
    }
    let mut own = BTreeSet::new();
    let Some(shader) = load_effect_shader(assets, &mut own) else {
        // Шейдер эффектов не читается -- это УРОВНЕВАЯ беда: без него не будет и статических
        // партиклей, поэтому она идёт в общую сводку.
        level_diagnostics.extend(own);
        return Vec::new();
    };
    let resolved: Vec<ParticleMaterial> = names
        .iter()
        .filter_map(|name| {
            resolve_effect_material(assets, &shader, name, &mut own).map(|(texture, state)| {
                ParticleMaterial {
                    name: (*name).to_owned(),
                    texture,
                    blend: state.blend,
                    alpha_test: state.alpha_test,
                }
            })
        })
        .collect();
    if resolved.len() != names.len() {
        eprintln!(
            "kdr effects: {} of {} event-effect material(s) resolved; missing ones simply never \
             draw",
            resolved.len(),
            names.len(),
        );
    }
    resolved
}

/// Resolves each distinct particle material once and keeps the systems whose material resolved.
pub(in crate::level::scene) fn resolve_particle_materials(
    assets: &Assets,
    shader: &ShaderFile,
    candidates: Vec<(String, String, ParticleSystem)>,
    loaded: &mut LoadedEffects,
    diagnostics: &mut BTreeSet<String>,
) {
    let mut resolved: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (system_name, material_name, system) in candidates {
        let material = match resolved.get(&material_name) {
            Some(index) => *index,
            None => {
                let index = resolve_effect_material(assets, shader, &material_name, diagnostics)
                    .map(|(texture, state)| {
                        loaded.particle_materials.push(ParticleMaterial {
                            name: material_name.clone(),
                            texture,
                            blend: state.blend,
                            alpha_test: state.alpha_test,
                        });
                        loaded.particle_materials.len() - 1
                    });
                resolved.insert(material_name.clone(), index);
                index
            }
        };
        if let Some(material) = material {
            loaded.particles.push(PlacedParticles {
                system_name,
                system,
                material,
            });
        }
    }
}

/// A per-placement seed for a particle system's generator.
///
/// Deterministic — it is the placement's own index in the level's effect list — so two captures of
/// the same map produce byte-identical particles. It is mixed rather than used raw because
/// consecutive seeds in the original's LCG produce visibly correlated first draws: every system's
/// first particle would otherwise come out at nearly the same random size.
pub(in crate::level::scene) fn particle_seed(placement: usize, row: usize) -> u32 {
    let index = (placement as u32).wrapping_mul(31).wrapping_add(row as u32);
    index.wrapping_mul(2_654_435_761)
}

/// Reads and parses the engine-wide effect shader file, recording why if it cannot.
pub(in crate::level::scene) fn load_effect_shader(
    assets: &Assets,
    diagnostics: &mut BTreeSet<String>,
) -> Option<ShaderFile> {
    let bytes = match assets.environment_shader_bytes(EFFECT_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no effects: {EFFECT_SHADER_PATH}: {error}"));
            return None;
        }
    };
    match ShaderFile::parse_bytes(&bytes) {
        Ok(shader) => Some(shader),
        Err(error) => {
            diagnostics.insert(format!("no effects: {EFFECT_SHADER_PATH}: {error}"));
            None
        }
    }
}

/// Resolves one effect material to its sprite texture and render state. `None` — with a diagnostic
/// — for a material the shader file does not define, one with no usable stage, or one whose
/// texture will not decode.
pub(in crate::level::scene) fn resolve_effect_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<(DecodedTexture, MaterialState)> {
    let Some(definition) = shader.definition(material_name) else {
        diagnostics.insert(format!(
            "effect material {material_name:?} missing from {EFFECT_SHADER_PATH}"
        ));
        return None;
    };
    let Some(base) = definition.base_material() else {
        diagnostics.insert(format!(
            "effect material {material_name:?} has no usable stage"
        ));
        return None;
    };
    match assets.texture_rgba(&base.texture) {
        Ok(texture) => Some((texture, definition.material_state())),
        Err(error) => {
            diagnostics.insert(format!("effect sprite {:?}: {error}", base.texture));
            None
        }
    }
}

/// The level's four tactical hex overlay materials -- `joint_grid`/`front_grid`/
/// `path_grid`/`land_grid`, all defined in [`EFFECT_SHADER_PATH`] alongside `halo` and the five
/// particle materials (`Shaders.sys/effects.shader:1607-1640`, confirmed on disk). Unlike
/// [`load_effects`] this never depends on the level's own placements -- the overlay exists whether
/// or not a level places any `general/floors/*/effect/*` record at all -- so it re-reads and
/// re-parses the shader file rather than threading [`load_effects`]'s already-parsed
/// [`ShaderFile`] through: a small, one-per-load cost against keeping the two concerns (placed
/// visual effects vs. this UI overlay) independent.
pub(in crate::level::scene) fn load_grid_materials(
    assets: &Assets,
    diagnostics: &mut BTreeSet<String>,
) -> GridMaterials {
    let Some(shader) = load_effect_shader(assets, diagnostics) else {
        return GridMaterials::default();
    };
    GridMaterials {
        path: resolve_grid_layer_material(assets, &shader, "path_grid", diagnostics),
        front: resolve_grid_layer_material(assets, &shader, "front_grid", diagnostics),
        joint: resolve_grid_layer_material(assets, &shader, "joint_grid", diagnostics),
        land: resolve_grid_layer_material(assets, &shader, "land_grid", diagnostics),
        // Пятый материал — `purewhite` конусов; живёт в ДРУГОМ
        // engine-wide файле, поэтому читается отдельно.
        contour: load_contour_material(assets, diagnostics),
    }
}

/// Материал БЕЛОГО КОНТУРА зон видимости — `purewhite` из
/// `shaders.sys/shaders.shader` (тот же engine-wide файл, что и тени; НЕ
/// [`EFFECT_SHADER_PATH`], где живут четыре слоя меток — проверено по корпусу:
/// `purewhite` объявлен строкой 1 shaders.shader и в effects.shader отсутствует).
///
/// Шипнутый `map` — `textures.sys/white.tga`, и это 64×64 равномерного (252,252,252)
/// (прочитано из шипнутого `datavz.pak`), но частичная распаковка `kdr_textures` файл не
/// носит. Поэтому промах текстуры — НЕ отказ от контуров: встроенная равномерная
/// заливка (252,252,252) пиксель-в-пиксель совпадает с шипнутой, а промах пишется в
/// диагностику как обычно.
pub(in crate::level::scene) fn load_contour_material(
    assets: &Assets,
    diagnostics: &mut BTreeSet<String>,
) -> Option<GridLayerMaterial> {
    const MATERIAL_NAME: &str = "purewhite";
    let bytes = match assets.environment_shader_bytes(SYSTEM_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!(
                "no visibility cones: {SYSTEM_SHADER_PATH}: {error}"
            ));
            return None;
        }
    };
    let shader = match ShaderFile::parse_bytes(&bytes) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!(
                "no visibility cones: {SYSTEM_SHADER_PATH}: {error}"
            ));
            return None;
        }
    };
    let state = shader.definition(MATERIAL_NAME).map(|d| d.material_state());
    let blend = state.map(|state| state.blend).unwrap_or(BlendMode::Opaque);
    match resolve_grid_layer_material(assets, &shader, MATERIAL_NAME, diagnostics) {
        Some(material) => Some(material),
        None => {
            diagnostics.insert(format!(
                "purewhite: textures.sys/white.tga не разрешился из корпуса — встроенная \
                 равномерная (252,252,252) заливка (шипнутый файл 64x64 uniform 252)"
            ));
            Some(GridLayerMaterial {
                texture: DecodedTexture::new(64, 64, [252u8, 252, 252, 255].repeat(4096))
                    .expect("фиксированный размер и длина сходятся"),
                blend,
            })
        }
    }
}

/// One grid overlay layer's material, through the exact same resolution
/// [`resolve_effect_material`] gives halos/particles -- these four materials are shaped
/// identically (`blendfunc blend`, one `map` stage, no `rgbGen`), so there is nothing layer-specific
/// to add on top.
pub(in crate::level::scene) fn resolve_grid_layer_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<GridLayerMaterial> {
    resolve_effect_material(assets, shader, material_name, diagnostics).map(|(texture, state)| {
        GridLayerMaterial {
            texture,
            blend: state.blend,
        }
    })
}

/// Where the halo and particle materials live. Not a per-level `.shader`: effect sprites are
/// engine-wide content, referenced by `3DEffects.txt` rather than by level geometry.
pub(in crate::level::scene) const EFFECT_SHADER_PATH: &str = "shaders.sys/effects.shader";

/// Engine-wide `shaders.sys/shaders.shader`: `person_simple_shadow`/`person_complex_shadow`
/// (`level/shadow_pass.rs`'s module doc) и — с KDR-147/TD-H03 — `purewhite`, белые контуры
/// зон видимости (`sub_443FA0`). Not a per-level `.shader`: the same file serves every map
/// in the original too.
pub(in crate::level::scene) const SYSTEM_SHADER_PATH: &str = "shaders.sys/shaders.shader";

/// Resolves the `person_complex_shadow` material this port draws (`level/shadow_pass.rs`'s module
/// doc: `system.video.shadowquality`'s shipped default of `6` selects `ComplexShadow`, and
/// `person_simple_shadow` -- otherwise a byte-identical stage -- is only what the original picks at
/// quality `1`). `None` -- with a diagnostic -- when the shader file or the material definition do
/// not resolve; a level's population then simply renders with no shadows, the same tolerant
/// contract [`resolve_effect_material`] already has for halos/particles.
pub(in crate::level::scene) fn resolve_shadow_material(
    assets: &Assets,
    shadow_rate: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Option<ShadowMaterial> {
    let bytes = match assets.environment_shader_bytes(SYSTEM_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no shadows: {SYSTEM_SHADER_PATH}: {error}"));
            return None;
        }
    };
    let shader = match ShaderFile::parse_bytes(&bytes) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("no shadows: {SYSTEM_SHADER_PATH}: {error}"));
            return None;
        }
    };
    const MATERIAL_NAME: &str = "person_complex_shadow";
    let Some(definition) = shader.definition(MATERIAL_NAME) else {
        diagnostics.insert(format!(
            "no shadows: material {MATERIAL_NAME:?} missing from {SYSTEM_SHADER_PATH}"
        ));
        return None;
    };
    // Deliberately NOT `definition.base_material()`: the shipped stage's own texture is the
    // placeholder `_absent_` (`level/shadow_pass.rs`'s module doc) -- only the blend/alpha-test
    // state is read off the material here, and the texture each shadow samples is rasterized at
    // runtime from its owner's own pose.
    let state = definition.material_state();
    Some(ShadowMaterial {
        blend: state.blend,
        shadow_rate,
    })
}

/// Attempts to build and prepare `level_name`'s skybox (M2.5 Task 7, design doc §6). `None` covers
/// every tolerated reason there is nothing to add: an unreadable `Scripts/levels.txt`, no row for
/// this level, a blank/`none` `Longshot` cell, or a referenced `.shader`/prepare failure -- each of
/// those is recorded in `diagnostics` (the caller's usual per-level diagnostic set) instead of
/// failing the level load. `bounds` is the level's own framing bounds, unaffected by the skybox
/// geometry itself: [`PreparedLevel::merge`] keeps `self`'s (the caller's un-merged level
/// assembly's) `bounds`, not the sky assembly's, so [`Camera::from_bounds`] still frames the
/// level, not the much larger sky cube.
pub(in crate::level::scene) fn load_skybox(
    assets: &Assets,
    level_name: &str,
    bounds: Obb3,
    diagnostics: &mut BTreeSet<String>,
) -> Option<StaticAssembly> {
    let levels_txt = match assets.levels_table_text() {
        Ok(text) => text,
        Err(error) => {
            diagnostics.insert(format!("no skybox: {error}"));
            return None;
        }
    };
    // Review finding: `environment_shader_name`'s `None` covers TWO of this function's own four
    // tolerated reasons (no `levels.txt` row for this level, e.g. `suburbia_night`; a blank/`none`
    // `Longshot` cell), and this `?` used to drop both without recording anything -- silently
    // contradicting this function's own doc comment, which promises every tolerated reason is
    // recorded. `environment_shader_name` deliberately does not distinguish the two (see its own
    // doc comment), so this is one diagnostic covering both, not two.
    let Some(environment) = skybox::environment_shader_name(&levels_txt, level_name) else {
        diagnostics.insert(format!(
            "no skybox: level {level_name:?} has no configured Longshot skybox in levels.txt"
        ));
        return None;
    };
    let shader = match skybox::load_environment_shader(assets, &environment) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("skybox {environment:?}: {error}"));
            return None;
        }
    };
    // Built once around the ORIGIN, not `bounds.center`: `Floor::Sky` (`gpu.rs`) re-centers this
    // cube on the camera's current position every frame, so its local geometry only needs to be
    // "big enough to read as distant, small enough to stay inside the far plane" -- it is never
    // baked to a fixed world position.
    //
    // The far-plane bound is on a cube CORNER, not its face center: a camera exactly at the cube's
    // center sees its farthest point (a corner) at distance `half_extent * sqrt(3)`, not
    // `half_extent` -- using `half_extent` alone (this module's first version of this fix) let
    // every corner/edge region of the cube exceed the far plane and clip, showing the clear color
    // through a visible gap between faces exactly where the play-test's "horizontal band" was.
    //
    // W5b: `far_clip` теперь — ИЗ ФАЙЛА, как у оригинала (`sub_413E40` читает
    // `far-clip-plane` аксессором `sub_4B1770`; шипнутый КДР — 600). Прежний источник порта
    // («своя» far по габаритам уровня, `(bounds*4).max(600)`) удалён вместе с формулой в
    // `Camera::far_plane` — оба конца цепочки теперь оригинальные: файл даёт far,
    // `skybox::half_extent` (≙ `sub_413E40`, литералы `0.99f`/`√3`) даёт ребро; диагональ куба
    // `s·√3 = far·0.99` вписана во фрустум с тем же запасом 1%, что у оригинала.
    let half_extent = skybox::half_extent(crate::level::camera::ClipPlanes::load(assets).far);
    let pieces = skybox::skybox_pieces([0.0, 0.0, 0.0], half_extent)
        .into_iter()
        .map(|piece| (piece, Floor::Sky, None));
    match assemble_static_level(assets, pieces, bounds, &shader, None) {
        Ok(assembly) => Some(assembly),
        Err(error) => {
            diagnostics.insert(format!("skybox {environment:?}: prepare failed: {error}"));
            None
        }
    }
}

/// Where the `.SKIN` piece materials (`hacker_body_shad` and its siblings) live. Engine-wide
/// content, not a per-level `.shader` -- a character's own material names never change with the
/// level it stands on, same reasoning as [`EFFECT_SHADER_PATH`].
pub(in crate::level::scene) const UNITS_SHADER_PATH: &str = "shaders.sys/units.shader";
