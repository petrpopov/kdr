//! Тесты скрытого хода: сколько кадров играется ход стороны ИИ.

use super::*;

/// Сдаёт ход и крутит кадры по 16 мс, пока ход не вернётся игроку; ответ — число кадров.
fn pass_the_turn_and_count_frames(scene: &mut GameScene) -> usize {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_end_turn();
    let mut left_player = scene.current_turn_side() != Some(turn::Side::Player);
    let mut frames = 0;
    while frames < 30_000 {
        scene.tick(std::time::Duration::from_millis(16), &mut ctx);
        frames += 1;
        if scene.current_turn_side() != Some(turn::Side::Player) {
            left_player = true;
        } else if left_player {
            break;
        }
    }
    frames
}

/// china_town, враг и мирные: когда камера никого не показывает, ход ИИ проходит за доли секунды (было ~6700 кадров = 107 с); когда показывает всех, идёт в реальном времени.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ai_turn_nobody_watches_plays_in_a_fraction_of_a_second() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    scene.turn.hidden_movement_checkboxes = 0;
    let hidden = pass_the_turn_and_count_frames(&mut scene);
    eprintln!("MEASURE hidden: {hidden} frames");
    assert!(
        hidden < 200,
        "скрытый ход ИИ занял {hidden} кадров по 16 мс"
    );

    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let shown = pass_the_turn_and_count_frames(&mut scene);
    eprintln!("MEASURE shown: {shown} frames");
    assert!(
        shown > 1000,
        "показываемый камерой ход обязан идти в реальном времени, а занял {shown} кадров"
    );
}
