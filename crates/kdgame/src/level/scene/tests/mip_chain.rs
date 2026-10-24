//! Цепочка mip-уровней на данных игры: быстрый путь (`generate_mip_chain`, кеш в текстуре) побайтно равен прежнему поканальному.

use crate::level::mipmap::tests::reference_mip_chain;

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn generated_mips_equal_the_reference_on_real_level_textures() {
    let scene = crate::testkit::load_level("china_town");
    let mut checked = 0usize;
    let mut generated = 0usize;
    for texture in scene.prepared().textures.iter() {
        let want = reference_mip_chain(texture.width, texture.height, &texture.rgba);
        let got =
            crate::level::mipmap::generate_mip_chain(texture.width, texture.height, &texture.rgba);
        assert_eq!(got.len(), want.len());
        for (new, old) in got.iter().zip(&want) {
            assert_eq!((new.width, new.height), (old.0, old.1));
            assert!(new.rgba == old.2, "уровень {}x{} расходится", old.0, old.1);
        }
        // Кеш текстуры: ровно то, что принимает wgpu, и пусто при поставочных уровнях.
        let cached = texture.generated_mips();
        if texture.shipped_mips.is_empty() {
            assert!(cached.len() <= want.len());
            for (new, old) in cached.iter().zip(&want) {
                assert!(new.rgba == old.2);
            }
            generated += 1;
        } else {
            assert!(cached.is_empty());
        }
        checked += 1;
    }
    assert!(checked > 20, "в пуле china_town текстур мало: {checked}");
    assert!(
        generated > 0,
        "нет ни одной текстуры с собственной цепочкой"
    );
}
