//! Загрузка уровня: эффекты, частицы, материалы сетки, тени, небо.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

/// Во что разрешились размещения `general/floors/*/effect/*` уровня. Каждое поле может быть пусто независимо: карта может разместить ореолы без частиц, частицы без ореолов или эффекты, которых порт пока не рисует, — тогда ни то ни другое.
#[derive(Default)]
pub(in crate::level::scene) struct LoadedEffects {
    pub(in crate::level::scene) halos: Vec<HaloInstance>,
    /// `None` (тогда [`Self::halos`] игнорируется), когда материал спрайта не разрешился.
    pub(in crate::level::scene) halo_material: Option<HaloMaterial>,
    pub(in crate::level::scene) particles: Vec<PlacedParticles>,
    pub(in crate::level::scene) particle_materials: Vec<ParticleMaterial>,
    /// Материалы под СОБЫТИЙНЫЕ эффекты — разрешаются по всей таблице `3DEffects.txt`, а не по размещениям карты, потому что имя системы называет игровое событие ([`crate::level::gpu::PreparedLevel::event_particle_materials`]).
    pub(in crate::level::scene) event_particle_materials: Vec<ParticleMaterial>,
}

/// Разрешает размещения `general/floors/*/effect/*` уровня в спрайты ореолов и системы частиц, каждую со своим материалом (`recon/HALO-EFFECTS.md`, `level/particles.rs`). Любая законная причина остаться ни с чем — карта не размещает эффектов, нет шипнутой таблицы эффектов, материала нет в `Shaders.sys/effects.shader` или его текстура не декодируется — записывается и терпится: это не отказ загрузки, уровень рисуется, как до эффектов. Ореолы и частицы разрешаются вместе, потому что идут из ОДНОГО списка размещений и одного файла шейдеров, и отчёт «не нарисовано» должен знать о обоих: построенная здесь система не должна числиться пропавшей.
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
    // Сначала материалы событийных эффектов: они нужны КАЖДОЙ карте, в том числе тем 21 из 32, что не размещают ни одного статического партикля (стреляют и взрываются везде). Поэтому шаг ДО проверки «карта не разместила эффектов» ниже.
    loaded.event_particle_materials = resolve_event_particle_materials(assets, &table, diagnostics);
    if document.effect_placements.is_empty() {
        return loaded;
    }
    let mut collection = HaloCollection::collect(&document.effect_placements, &table);
    // Строится до разрешения материалов, чтобы отчёт «не нарисовано» ниже отличал систему, которую порт не моделирует (остаётся в отчёте), от моделируемой, но не оттекстуренной (отбрасывается здесь и отдельно сообщается `resolve_effect_material`).
    let candidates = collect_particle_systems(document, &table, density, diagnostics);
    let shader = (!collection.instances.is_empty() || !candidates.is_empty())
        .then(|| load_effect_shader(assets, diagnostics))
        .flatten();
    if let Some(shader) = shader {
        if !collection.instances.is_empty() {
            // Каждая система ореолов шипнутого корпуса рисуется одним материалом (утверждает корпусной тест), поэтому материал первой точен сегодня. Будущая система с другим материалом потребует второго прохода — об этом сказано, а не нарисовано молча тем же. Частицы ниже так НЕ трактуются: их пять шипнутых систем называют пять разных материалов.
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
                    // Спрайт ореола — на видеокарту фоновым потоком (одним уровнем, как его читает проход ореолов).
                    crate::level::gpu::offer_early_upload([("halo sprite", &texture)], true);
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

/// Системы, всё ещё не достигающие экрана, из тех, что [`HaloCollection`] не смогла разрешить. Система, построенная этим загрузчиком как частицы, рисуется и выпадает из отчёта о пробелах, хотя коллекция ореолов, знающая только ореолы, её посчитала. В отчёте остаётся то, что реально отсутствует: VFX оружия/взрывов и записи `light(...)` — инертные остатки редактора: загрузчик берёт light-запись, только когда у узла есть свойство с ИМЕНЕМ `light`, а на шипнутых картах такого нет (`0x41E660`), так что оригинал из них тоже ничего не создаёт. Пропуск — верное поведение, а не пробел.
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

/// Строит по одной [`ParticleSystem`] на частичную строку каждого размещения, в порядке размещения. Возвращает их в паре с именами системы и материала, а не с готовыми материалами, чтобы файл шейдеров читался один раз на уровень, а не на размещение.
pub(in crate::level::scene) fn collect_particle_systems(
    document: &LevelDocument,
    table: &EffectTable,
    density: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<(String, String, ParticleSystem)> {
    let mut candidates = Vec::new();
    for (index, placement) in document.effect_placements.iter().enumerate() {
        for (row, def) in table.particle_effects(&placement.system).iter().enumerate() {
            // `now = 0.0`: часы уровня стартуют с нуля (`GameScene::clock_seconds`), а начальная популяция системы размазана по её времени жизни конструктором, поэтому предварительно бросать ничего не нужно, чтобы она не пульсировала в такт.
            match ParticleSystem::from_def(
                def,
                placement.position(),
                // Статические размещения одноточечные — направление нулевое.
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

/// Разрешает материалы под событийные эффекты — все партикль-материалы таблицы разом. Пустой список, если файл шейдеров не читается: событийные эффекты тогда не рисуются, как и статические, а уровень грузится по-прежнему. ⚠️ Свой набор диагностик, не уровневый: спрашиваются материалы ВСЕЙ таблицы, а не размещённого картой; ненайденный из них об уровне ничего не говорит — только то, что порт не сможет нарисовать один класс эффектов, если такое событие случится. Уровневая сводка («что карта разместила и что из этого не нарисовалось») от такого шума потеряла бы смысл: каждая корпусная карта получила бы одинаковые семь строк. Итог печатается одной строкой.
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
        // Шейдер эффектов не читается — УРОВНЕВАЯ беда: без него не будет и статических партиклей, поэтому она идёт в общую сводку.
        level_diagnostics.extend(own);
        return Vec::new();
    };
    // Спрайты всех событийных материалов декодируются разом и параллельно (кеш запуска); цикл ниже разрешает их по порядку уже готовыми.
    let _ = crate::level::assets::decode_textures(
        assets,
        names.iter().filter_map(|name| {
            shader
                .definition(name)
                .and_then(ShaderDef::base_material)
                .map(|base| base.texture)
        }),
    );
    let resolved: Vec<ParticleMaterial> = names
        .iter()
        .filter_map(|name| {
            resolve_effect_material(assets, &shader, name, &mut own).map(|(texture, state)| {
                ParticleMaterial {
                    name: (*name).to_owned(),
                    texture,
                    blend: state.blend,
                    alpha_test: state.alpha_test,
                    stage: effect_stage(&shader, name),
                }
            })
        })
        .collect();
    // Спрайты событийных эффектов одинаковы на любой карте: фоновая заливка кладёт их в видеокеш один раз на запуск.
    crate::level::gpu::offer_early_upload(
        resolved
            .iter()
            .map(|material| (material.name.as_str(), &material.texture)),
        false,
    );
    if resolved.len() != names.len() {
        for line in &own {
            eprintln!("kdrport effects: {line}");
        }
        eprintln!(
            "kdrport effects: {} of {} event-effect material(s) resolved; missing ones simply never \
             draw",
            resolved.len(),
            names.len(),
        );
    }
    resolved
}

/// Разрешает каждый различный партикль-материал один раз и оставляет системы, чей материал разрешился.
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
                        crate::level::gpu::offer_early_upload(
                            [(material_name.as_str(), &texture)],
                            false,
                        );
                        loaded.particle_materials.push(ParticleMaterial {
                            name: material_name.clone(),
                            texture,
                            blend: state.blend,
                            alpha_test: state.alpha_test,
                            stage: effect_stage(shader, &material_name),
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

/// Посчётное зерно генератора системы частиц для размещения. Детерминировано — это индекс самого размещения в списке эффектов уровня, поэтому две капчуры одной карты дают побайтно одинаковые частицы. Оно ПЕРЕМЕШАНО, а не берётся сырым: последовательные зёрна LCG оригинала дают заметно коррелированные первые броски, и первая частица каждой системы выходила бы почти одного случайного размера.
pub(in crate::level::scene) fn particle_seed(placement: usize, row: usize) -> u32 {
    let index = (placement as u32).wrapping_mul(31).wrapping_add(row as u32);
    index.wrapping_mul(2_654_435_761)
}

/// Общий файл шейдеров движка (`shaders.sys/*.shader`) из кеша запуска: читается и разбирается ОДИН раз на запуск (раньше `effects.shader` разбирался до четырёх раз за загрузку, `units.shader` до трёх, `shaders.shader` дважды), дальше раздаётся через `Arc`. `Err` — готовый текст причины (чтение или разбор), вызывающий подставляет его в свою строку диагностики. Зовётся и из рабочих потоков.
pub(in crate::level::scene) fn shared_shader(
    assets: &Assets,
    path: &str,
) -> Result<Arc<ShaderFile>, String> {
    assets
        .memo()
        .get_or_make(&format!("shader-file\0{path}"), || {
            let bytes = assets
                .environment_shader_bytes(path)
                .map_err(|error| error.to_string())?;
            ShaderFile::parse_bytes(&bytes)
                .map(Arc::new)
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .clone()
}

/// Читает и разбирает общий файл шейдеров эффектов движка, записывая причину при отказе.
pub(in crate::level::scene) fn load_effect_shader(
    assets: &Assets,
    diagnostics: &mut BTreeSet<String>,
) -> Option<Arc<ShaderFile>> {
    match shared_shader(assets, EFFECT_SHADER_PATH) {
        Ok(shader) => Some(shader),
        Err(error) => {
            diagnostics.insert(format!("no effects: {EFFECT_SHADER_PATH}: {error}"));
            None
        }
    }
}

/// Сочетание цвета и `tcMod` первой рисуемой стадии материала эффекта. Нет определения или стадии — стадия без директив (цвет вершины не читается).
fn effect_stage(shader: &ShaderFile, material_name: &str) -> ParticleStage {
    shader
        .definition(material_name)
        .and_then(|definition| definition.stage_list().stages.into_iter().next())
        .map_or_else(ParticleStage::default, |stage| ParticleStage {
            rgb_gen: stage.rgb_gen,
            alpha_gen: stage.alpha_gen,
            tcmod: stage.tcmod,
        })
}

/// Разрешает один материал эффекта в текстуру спрайта и состояние рендера. `None` (с диагностикой) для материала, которого файл шейдеров не определяет, без пригодного прохода или с недекодируемой текстурой.
pub(in crate::level::scene) fn resolve_effect_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<(Arc<DecodedTexture>, MaterialState)> {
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
    // Спрайт из кеша запуска, без копии пикселей: общий `Arc` служит и ключом видеокеша между картами.
    match crate::level::assets::texture_shared(assets, &base.texture) {
        Ok(texture) => Some((texture, definition.material_state())),
        Err(error) => {
            diagnostics.insert(format!("effect sprite {:?}: {error}", base.texture));
            None
        }
    }
}

/// Четыре материала тактического оверлея гексов — `joint_grid`/`front_grid`/`path_grid`/`land_grid`, определённые в [`EFFECT_SHADER_PATH`] рядом с `halo` и пятью партикль-материалами (`Shaders.sys/effects.shader:1607-1640`, подтверждено на диске). В отличие от [`load_effects`], от размещений уровня не зависит — оверлей есть, размещает карта записи `general/floors/*/effect/*` или нет, — поэтому файл шейдеров перечитывается и разбирается заново, а не пробрасывается разобранный [`ShaderFile`] из [`load_effects`]: небольшая цена раз за загрузку против независимости двух забот (размещённые визуальные эффекты и оверлей интерфейса).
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
        // Пятый материал — `purewhite` конусов: живёт в ДРУГОМ общем файле движка, читается отдельно.
        contour: load_contour_material(assets, diagnostics),
    }
}

/// Материал БЕЛОГО КОНТУРА зон видимости — `purewhite` из `shaders.sys/shaders.shader` (тот же общий файл, что у теней; НЕ [`EFFECT_SHADER_PATH`], где живут четыре слоя меток: `purewhite` объявлен строкой 1 shaders.shader и в effects.shader отсутствует). Шипнутый `map` — `textures.sys/white.tga`, 64×64 равномерного (252,252,252) (прочитано из шипнутого `datavz.pak`), но частичная распаковка `kdr_textures` файл не носит. Поэтому промах текстуры — НЕ отказ от контуров: встроенная равномерная заливка (252,252,252) пиксель-в-пиксель совпадает с шипнутой, а промах пишется в диагностику как обычно.
pub(in crate::level::scene) fn load_contour_material(
    assets: &Assets,
    diagnostics: &mut BTreeSet<String>,
) -> Option<GridLayerMaterial> {
    const MATERIAL_NAME: &str = "purewhite";
    let shader = match shared_shader(assets, SYSTEM_SHADER_PATH) {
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
            diagnostics.insert(
                "purewhite: textures.sys/white.tga не разрешился из корпуса — встроенная \
                 равномерная (252,252,252) заливка (шипнутый файл 64x64 uniform 252)"
                    .to_string(),
            );
            Some(GridLayerMaterial {
                texture: DecodedTexture::new(64, 64, [252u8, 252, 252, 255].repeat(4096))
                    .expect("фиксированный размер и длина сходятся"),
                blend,
            })
        }
    }
}

/// Материал одного слоя оверлея сетки — тем же разрешением, что [`resolve_effect_material`] даёт ореолам/частицам: эти четыре материала устроены одинаково (`blendfunc blend`, один проход `map`, без `rgbGen`), добавлять специфичного для слоя нечего.
pub(in crate::level::scene) fn resolve_grid_layer_material(
    assets: &Assets,
    shader: &ShaderFile,
    material_name: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<GridLayerMaterial> {
    resolve_effect_material(assets, shader, material_name, diagnostics).map(|(texture, state)| {
        GridLayerMaterial {
            texture: DecodedTexture::clone(&texture),
            blend: state.blend,
        }
    })
}

/// Где живут материалы ореолов и частиц. Не `.shader` уровня: спрайты эффектов — содержимое движка в целом, на них ссылается `3DEffects.txt`, а не геометрия уровня.
pub(in crate::level::scene) const EFFECT_SHADER_PATH: &str = "shaders.sys/effects.shader";

/// Общий `shaders.sys/shaders.shader`: `person_simple_shadow`/`person_complex_shadow` (док модуля `level/shadow_pass.rs`) и `purewhite` — белые контуры зон видимости (`sub_443FA0`). Не `.shader` уровня: у оригинала тот же файл обслуживает каждую карту.
pub(in crate::level::scene) const SYSTEM_SHADER_PATH: &str = "shaders.sys/shaders.shader";

/// Пятно `SimpleShadow` (`sub_4516E0`).
const SIMPLE_SHADOW_TEXTURE: &str = "textures.sys/simpleshadow.tga";

/// Разрешает материал `person_complex_shadow`, который рисует порт (док модуля `level/shadow_pass.rs`: шипнутый `system.video.shadowquality = 6` выбирает `ComplexShadow`, а `person_simple_shadow` — иначе побайтно тот же проход — оригинал берёт лишь на качестве `1`). `None` (с диагностикой), когда файл шейдеров или определение материала не разрешились: население уровня тогда рисуется без теней, тот же терпимый контракт, что у [`resolve_effect_material`] для ореолов/частиц.
pub(in crate::level::scene) fn resolve_shadow_material(
    assets: &Assets,
    shadow_rate: f32,
    diagnostics: &mut BTreeSet<String>,
) -> Option<ShadowMaterial> {
    let shader = match shared_shader(assets, SYSTEM_SHADER_PATH) {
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
    // Нарочно НЕ `definition.base_material()`: собственная текстура шипнутого прохода — заглушка `_absent_` (док модуля `level/shadow_pass.rs`); здесь читается только состояние blend/alpha-test материала, а текстуру каждой тени растеризуют в рантайме по позе её владельца.
    let state = definition.material_state();
    // `system.video.shadowquality == 1` — `SimpleShadow` (`sub_4516E0`): текстуру пятна `sub_4516E0` задаёт строкой `textures.sys/simpleshadow.tga` через `vt+36`. На остальных качествах она не нужна.
    let simple_texture = (crate::core::config::registry_int("system.video.shadowquality") == 1)
        .then(|| match assets.texture_rgba(SIMPLE_SHADOW_TEXTURE) {
            Ok(texture) => Some(texture),
            Err(error) => {
                diagnostics.insert(format!(
                    "simple shadow {SIMPLE_SHADOW_TEXTURE:?}: {error} -- силуэт 8x8 вместо пятна"
                ));
                None
            }
        })
        .flatten();
    Some(ShadowMaterial {
        blend: state.blend,
        shadow_rate,
        simple_texture,
    })
}

/// Строит и подготавливает небо `level_name` (дизайн-док §6). `None` покрывает каждую терпимую причину, по которой добавить нечего: нечитаемый `Scripts/levels.txt`, нет строки для этого уровня, пустая/`none` ячейка `Longshot`, ошибка ссылочного `.shader` или подготовки — каждая записывается в `diagnostics` (обычный уровневый набор вызывающего), а не роняет загрузку. `bounds` — собственные габариты кадрирования уровня, геометрией неба не затрагиваются: [`PreparedLevel::merge`] сохраняет `bounds` `self` (несклеенной сборки уровня), а не сборки неба, так что [`Camera::from_bounds`] кадрирует уровень, а не куда больший куб неба.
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
    // `None` у `environment_shader_name` покрывает ДВЕ из четырёх терпимых причин функции (нет строки `levels.txt` для этого уровня, например `suburbia_night`; пустая/`none` ячейка `Longshot`), и `?` раньше бросал обе, ничего не записав — вопреки доку функции, обещающему запись каждой терпимой причины. Метод нарочно их не различает (см. его док), поэтому диагностика одна на обе.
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
    // Строится один раз вокруг НАЧАЛА координат, а не `bounds.center`: `Floor::Sky` (`gpu.rs`) каждый кадр центрирует куб на текущей позиции камеры, и его локальной геометрии достаточно быть «достаточно большой, чтобы читаться далёкой, и достаточно малой, чтобы остаться внутри дальней плоскости»; к фиксированной мировой позиции она не запекается. Предел дальней плоскости считается по УГЛУ куба, а не центру грани: камера ровно в центре видит самую дальнюю точку (угол) на `half_extent * sqrt(3)`, а не `half_extent` — с одним `half_extent` каждая угловая и рёберная область куба вылезала за дальнюю плоскость и обрезалась, показывая цвет очистки в видимой щели между гранями (так выглядела «горизонтальная полоса» плейтеста).
    // `far_clip` — ИЗ ФАЙЛА, как у оригинала (`sub_413E40` читает `far-clip-plane` аксессором `sub_4B1770`; шипнутый КДР — 600). Прежний источник порта («своя» far по габаритам уровня, `(bounds*4).max(600)`) удалён вместе с формулой в `Camera::far_plane`: оба конца цепочки оригинальные — файл даёт far, `skybox::half_extent` (≙ `sub_413E40`, литералы `0.99f`/`√3`) даёт ребро; диагональ куба `s·√3 = far·0.99` вписана во фрустум с тем же запасом 1%, что у оригинала.
    let half_extent = skybox::half_extent(crate::level::camera::ClipPlanes::load(assets).far);
    let pieces = skybox::skybox_pieces([0.0, 0.0, 0.0], half_extent)
        .into_iter()
        .map(|piece| (piece, Floor::Sky, None, SECOND_UV_AS_IS));
    match assemble_static_level(assets, pieces, bounds, &shader, None) {
        Ok(assembly) => Some(assembly),
        Err(error) => {
            diagnostics.insert(format!("skybox {environment:?}: prepare failed: {error}"));
            None
        }
    }
}

/// Где живут материалы кусков `.SKIN` (`hacker_body_shad` и братья). Содержимое движка в целом, не `.shader` уровня: имена материалов персонажа от уровня, на котором он стоит, не меняются (то же рассуждение, что у [`EFFECT_SHADER_PATH`]).
pub(in crate::level::scene) const UNITS_SHADER_PATH: &str = "shaders.sys/units.shader";

/// Фоновый прогрев кеша запуска для стадии эффектов: общий шейдер эффектов и спрайты всех событийных материалов. Зовётся из рабочего потока параллельно с главным; пишет только в [`Assets::memo`], диагностики не печатает.
pub(in crate::level::scene) fn prewarm_effects(assets: &Assets) {
    let Ok(text) = assets.effects_table_text() else {
        return;
    };
    let table = EffectTable::parse(&text);
    let Ok(shader) = shared_shader(assets, EFFECT_SHADER_PATH) else {
        return;
    };
    let _ = crate::level::assets::decode_textures_quiet(
        assets,
        table.particle_materials().iter().filter_map(|name| {
            shader
                .definition(name)
                .and_then(ShaderDef::base_material)
                .map(|base| base.texture)
        }),
    );
}
