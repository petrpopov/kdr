//! Текстуры спрайтов эффектов дошли до GPU с настоящим альфа-каналом: края прозрачны, а не залиты.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;

#[test]
fn effect_sprite_textures_keep_transparent_corners() {
    let assets = Assets::new(game_dir());
    // (путь, у кого углы должны быть прозрачны по альфе)
    for name in [
        "readyeffects/hit/grenade_ring.tga",
        "readyeffects/hit/grenade_ring2.tga",
        "readyeffects/hit/grenade_explosion.tga",
        "readyeffects/hit/smoke.tga",
        "weapons/hit_blood.tga",
    ] {
        let logical = format!("textures.sys/{name}");
        let texture = assets
            .texture_rgba(&logical)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let corner = texture.rgba[3];
        assert_eq!(corner, 0, "{name}: угол обязан быть прозрачным");
    }
    // Без альфы (24 бита, чёрный фон) — материалы `src_alpha one` / `inv_dst_color one`: края чёрные, аддитивное смешение их не видит.
    for name in [
        "readyeffects/hit/grenade_smoke.tga",
        "readyeffects/hit/spark.tga",
    ] {
        let logical = format!("textures.sys/{name}");
        let texture = assets
            .texture_rgba(&logical)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(&texture.rgba[0..3], &[0, 0, 0], "{name}: угол чёрный");
    }
}
