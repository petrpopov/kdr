//! Прогрев конвейеров уровня: пока читается карта, фоновый поток создаёт шейдеры и самые ходовые конвейеры основного прохода и кладёт их в кеш устройства ([`super::cache::shared`]). Так первый заход на карту не платит за компиляцию шейдеров видеодрайвером (на холодном кеше драйвера это сотни миллисекунд), а [`GpuLevel::create`] находит готовое.
//!
//! Картинку не меняет: создаются те же объекты по тем же ключам, что и при сборке уровня; набор ключей лишь догадка о частых состояниях, недостающее создаётся на сборке как раньше. Один раз на устройство.

use super::*;

/// Набор ключей, которые встречаются почти на любой карте: каждый вид шейдера с непрозрачным, альфа- и аддитивным смешиванием, без отсечения и с отсечением задних граней (лицевая сторона `Cw` — конвенция `general/basis`).
fn common_keys(lightmapped: bool) -> Vec<PipelineKey> {
    let kinds = [
        ShaderKind::Texture,
        ShaderKind::FoldedLightmap,
        ShaderKind::StageLightmap,
        ShaderKind::Reflection,
        ShaderKind::FoldedPair,
    ];
    let blends = [
        (PipelineBlend::Opaque, true),
        (
            PipelineBlend::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::InvSrcAlpha,
            },
            false,
        ),
        (
            PipelineBlend::Blend {
                source: BlendFactor::One,
                destination: BlendFactor::One,
            },
            false,
        ),
    ];
    let mut keys = Vec::new();
    for shader in kinds {
        // Шейдеры атласа без атласа не бывают (`create_pipeline_variant`).
        if !lightmapped
            && matches!(
                shader,
                ShaderKind::FoldedLightmap | ShaderKind::StageLightmap
            )
        {
            continue;
        }
        for (blend, depth_write) in blends {
            for cull in [CullMode::None, CullMode::Back] {
                keys.push(PipelineKey {
                    shader,
                    blend,
                    cull,
                    front_face: wgpu::FrontFace::Cw,
                    depth_write,
                    depth_equal: false,
                    zbias: None,
                });
            }
        }
    }
    keys
}

/// Строит ходовые конвейеры обоих вариантов уровня (с атласом и без). Зовётся на фоновом потоке один раз на устройство; ничего не делает для незарегистрированного.
pub(super) fn warm_level_pipelines(device: &wgpu::Device) {
    if !cache::claim_warm(device) {
        return;
    }
    for lightmapped in [false, true] {
        let layouts = Layouts::new(device, lightmapped);
        let _ = compile_level_pipelines(device, &layouts, lightmapped, common_keys(lightmapped));
    }
    cache::save_pipeline_cache(device);
}
