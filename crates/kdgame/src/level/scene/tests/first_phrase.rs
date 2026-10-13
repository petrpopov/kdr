//! «Первая фраза» КДР 1.8 (`FirstPhraseDrv`, [`crate::logic::first_phrase`]) на настоящей h_house
//! 1.8: ходьба игрока, в начале которой ходок видит NPC с несказанной первой фразой, не
//! начинается; NPC поворачивается к ходоку и говорит первую фразу. На ремастере колонки `first`
//! нет — механизм выключен.
//!
//! Данные 1.8 — `/Volumes/T7/Games/ParadiseCracked_1.8.0`; нет каталога — тест пропускается с
//! сообщением. Тексты не зашиты: строка окна сверяется с ключом из таблицы перевода.

use super::*;

const PC18_DIR: &str = "/Volumes/T7/Games/ParadiseCracked_1.8.0";

/// h_house 1.8 с кампанией без триггеров ([`quiet_after_load`]): ни одно задание не отзовётся на
/// разговор, и ответ NPC — его собственная фраза.
fn pc18_h_house() -> Option<GameScene> {
    let dir = std::path::PathBuf::from(PC18_DIR);
    if !dir.is_dir() {
        eprintln!("нет данных 1.8 в {PC18_DIR} — тест пропущен");
        return None;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::hero_records::reset();
    pin_level_rng("h_house");
    let scene = GameScene::load(Rc::new(Assets::new(dir)), "h_house")
        .unwrap_or_else(|error| panic!("h_house 1.8 must load: {error}"));
    quiet_after_load();
    Some(scene)
}

/// Маршрут выбранного тела к самой дальней достижимой клетке.
fn far_route(scene: &GameScene, body: usize) -> Vec<usize> {
    let start_hex = scene.body(body).hex;
    let sealed = scene.world.sealed_grid.clone().expect("walkable grid");
    let field = PassField::compute(&sealed, start_hex, |_| None);
    let (_, target) = (0..sealed.hexes.len())
        .filter(|&hex| hex != start_hex)
        .filter_map(|hex| field.distance(hex).map(|hops| (hops, hex)))
        .max_by_key(|&(hops, hex)| (hops, hex))
        .expect("some hex is reachable");
    field.path_to(&sealed, target).expect("route")
}

fn tick_frames(scene: &mut GameScene, frames: usize, until: impl Fn(&GameScene) -> bool) -> bool {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for _ in 0..frames {
        if until(scene) {
            return true;
        }
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
    until(scene)
}

#[cfg_attr(not(feature = "scene"), ignore = "нужны данные 1.8: --features scene")]
#[test]
fn a_seen_npc_turns_to_the_walker_and_says_its_first_phrase() {
    let Some(mut scene) = pc18_h_house() else {
        return;
    };
    assert!(
        scene.first_phrase_enabled(),
        "перевод 1.8 пишет колонку first"
    );
    let walker = scene.world.selected.expect("h_house enters with a body up");
    let npc = scene
        .body_by_sys_name("bartolomiu")
        .expect("Бартоломью на h_house");
    assert!(scene.has_first_phrase("bartolomiu"));
    let route = far_route(&scene, walker);

    // Слово ИИ бита 0x400 не несёт: наблюдатель не заводится.
    let start_hex = scene.body(walker).hex;
    assert!(scene.start_move_along(walker, &route, activity::MASK_MOVE));
    assert!(scene.movement.first_phrase.is_none());
    scene.movement.active.clear();
    scene.body_mut(walker).hex = start_hex;

    // Слово игрока: Бартоломью виден уже на старте — первый шаг отказан, драйвер держит активность.
    let seen = scene.first_phrase_sightings(
        walker,
        start_hex,
        Vec3::from_array(scene.body(walker).position),
        scene.body(walker).facing_degrees,
    );
    assert!(
        seen.contains(&npc),
        "стенд: ходок видит Бартоломью с места ({seen:?})"
    );
    assert!(!scene.start_move_along(walker, &route, activity::MASK_MOVE_PLAYER));
    assert!(!scene.is_moving(), "ходьба не началась");
    assert!(scene.first_phrase_holds(Some(walker)));
    assert!(
        scene.activity_running(),
        "держащий драйвер — живая активность"
    );

    assert!(
        tick_frames(&mut scene, 400, |scene| scene.say_line().is_some()),
        "окно первой фразы открылось"
    );
    let wanted = scene.facing_from_body_to(npc, walker).expect("facing");
    let facing = scene.body(npc).facing_degrees.to_radians();
    assert!(
        crate::logic::activity::is_turned_onto(facing, wanted) || (facing - wanted).abs() < 1e-3,
        "Бартоломью повернулся к ходоку: {facing} против {wanted}"
    );
    let keys = scene
        .say
        .random_phrases
        .first_keys("bartolomiu", 0)
        .to_vec();
    let display = scene.body(npc).display_name.clone();
    let line = scene.say_line().expect("line").to_owned();
    assert!(
        keys.iter().any(|key| {
            crate::logic::say::SayRecord::compose(
                "bartolomiu",
                &display,
                &scene.say.phrases.say(key),
            )
            .line
                == line
        }),
        "в окне первая фраза Бартоломью: {line}"
    );
    assert!(
        crate::logic::campaign::peek(|c| c.first_phrase().said.contains("bartolomiu"))
            .unwrap_or(false)
    );

    // Окно закрыто — очередь пуста, драйвер снимается; второй раз фраза не звучит.
    assert!(scene.close_say_window());
    assert!(tick_frames(&mut scene, 20, |scene| scene
        .movement
        .first_phrase
        .is_none()));
    assert!(!scene.activity_running());
    assert!(scene.start_move_along(walker, &route, activity::MASK_MOVE_PLAYER));
    assert!(scene.is_moving(), "сказанная фраза ходьбу больше не держит");
}

/// Ремастер колонки `first` не несёт: тот же приказ игрока идёт, наблюдатель не заводится.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_remaster_has_no_first_phrase() {
    crate::logic::campaign::reset();
    let mut scene = real_h_house();
    assert!(!scene.first_phrase_enabled());
    let walker = scene.world.selected.expect("h_house enters with a body up");
    let route = far_route(&scene, walker);
    assert!(scene.start_move_along(walker, &route, activity::MASK_MOVE_PLAYER));
    assert!(scene.movement.first_phrase.is_none());
}
