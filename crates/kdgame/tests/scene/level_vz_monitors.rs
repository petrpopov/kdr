//! Мониторы «Власти Закона» на `pd_5floor` (`pd_monitor`, `pd_monitor01`, `monit`): слой шума
//! `vid_noise01` оригинал складывает на вторую стадию устройства с `BLENDTEXTUREALPHA` поверх
//! смешиваемого `vid_noise` — один проход. Нужен сток 1.64 (`KDR_STOCK_DIR`).

use crate::common::stock_dir;
use kdgame::data::vfs::Assets;
use kdgame::level::gpu::StageSource;
use kdgame::level::scene::GameScene;
use kdgame::level::shader::SecondUnitOp;
use std::rc::Rc;

/// {ДИЗ} `sub_4B4980`: пара `vid_noise` (`blend`) + `vid_noise01` (`blend`) складывается
/// (`DESTBLEND[a−1] = INVSRCALPHA`, `SRCBLEND[a] = SRCALPHA`) в `BLENDTEXTUREALPHA`. Раньше порт
/// рисовал `vid_noise01` отдельным проходом по UV лайтмапа, а у граней `nolightmap` этот UV —
/// одна точка `(-1, -1)`: весь экран монитора каждый кадр заливался одним случайным текселем шума —
/// мониторы мигали.
#[test]
fn power_of_law_monitors_draw_both_noise_layers_in_one_pass() {
    let Some(base) = stock_dir() else {
        return;
    };
    if !base.join("polmis.exe").is_file() && !base.join("Data/Scripts.pak").is_file() {
        kdgame::testkit::skip::no_data(format!("нет стока 1.64 в {base:?}"));
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(assets, "pd_5floor").expect("pd_5floor грузится");
    let prepared = scene.prepared();
    let mut monitors = 0;
    for draw in prepared.draws.iter() {
        let name = draw.name.to_ascii_lowercase();
        if !(name == "monit" || name.starts_with("pd_monitor")) {
            continue;
        }
        monitors += 1;
        let paired: Vec<_> = draw
            .stages
            .iter()
            .filter_map(|stage| stage.second.as_ref())
            .collect();
        assert_eq!(paired.len(), 1, "{name}: один проход из двух стадий");
        let partner = paired[0];
        assert_eq!(partner.op, SecondUnitOp::BlendTextureAlpha, "{name}");
        let StageSource::Texture(index) = partner.source else {
            panic!("{name}: слой — текстура шума");
        };
        assert!(
            prepared.texture_keys[index].ends_with("f_x/vid_noise01.tga"),
            "{name}: {}",
            prepared.texture_keys[index]
        );
        assert!(
            !draw.stages.iter().any(|stage| matches!(
                stage.source,
                StageSource::Texture(i) if prepared.texture_keys[i].ends_with("vid_noise01.tga")
            )),
            "{name}: отдельного прохода vid_noise01 нет"
        );
    }
    assert_eq!(monitors, 3, "monit, pd_monitor, pd_monitor01");
}
