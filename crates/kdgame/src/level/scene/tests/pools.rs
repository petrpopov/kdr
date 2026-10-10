//! Тесты сцены: пулы щитов и брошенных камер, горящая земля — сейв, звук, зрение.

use super::*;

/// Первое тело игрока с силой и ловкостью — бросающий.
fn player_thrower(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
                && placement.dexterity.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats")
}

/// Кладёт предмет в слот быстрого доступа бросающего и отвечает точкой прицела в метре от него.
fn arm_thrower(scene: &mut GameScene, thrower: usize, item: carried::Carried) -> [f32; 3] {
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(27);
    storage.place(24, item);
    scene.body_mut(thrower).inventory = storage;
    scene.body_mut(thrower).fast_access = true;
    scene.body_mut(thrower).fast_access_slot = Some(24);
    let at = scene.body(thrower).position;
    [at[0] + 1.0, at[1], at[2]]
}

fn shield_charge(turns: i32, radius: f32) -> ShieldCharge {
    ShieldCharge {
        turns,
        radius,
        effect: "spc_shield".to_owned(),
    }
}

/// Камеру бросают тем же путём, что щит (`CameraShieldThrowManager`, `sub_5BEEE0` → `sub_52C680`): предмет уходит из рюкзака, запись пула встаёт в точку прицела, живёт `charge` ходов игрока, радиус обзора — `range`, сторона — бросившего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thrown_camera_lands_where_aimed_remembers_its_side_and_lives_its_charge_in_turns() {
    let mut scene = real_h_house();
    let thrower = player_thrower(&scene);
    let row = scene
        .level
        .item_tables
        .equipment
        .get("handycam")
        .expect("equipment.txt carries handycam")
        .clone();
    let (charge, range) = (row.charge.expect("charge"), row.range.expect("range"));
    let aim = arm_thrower(
        &mut scene,
        thrower,
        carried::Carried::Camera("handycam".to_owned()),
    );
    let team = scene.body(thrower).team.clone();
    assert!(
        scene.debug_throw_between(thrower, aim),
        "a camera is a mask-772 item: the throw is accepted"
    );
    assert!(
        scene.debug_cameras().is_empty(),
        "nothing lies before landing"
    );
    scene.debug_finish_throw();
    assert_eq!(
        scene.body(thrower).inventory.slot(24),
        None,
        "the camera left the pack and is not coming back"
    );
    let cameras = scene.debug_cameras();
    assert_eq!(cameras.len(), 1, "one camera lies: {cameras:?}");
    let (at, turns, reach, side) = cameras[0].clone();
    assert_eq!(at, aim, "it lies EXACTLY where it was aimed");
    assert_eq!(turns, charge, "lifetime is the `charge` column");
    assert!((reach - range).abs() < f32::EPSILON, "range column");
    assert_eq!(side, team, "side of the thrower");
    assert!(scene.debug_shields().is_empty(), "a camera is not a shield");
    for _ in 0..charge - 1 {
        scene.tick_shields();
        assert_eq!(scene.debug_cameras().len(), 1, "still lying");
    }
    scene.tick_shields();
    assert!(
        scene.debug_cameras().is_empty(),
        "gone after `charge` turns"
    );
}

/// Чужое тело в тумане, которое видит только брошенная камера команды: камера снимает с него туман; чужая камера (другой команды) и камера вне радиуса — нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thrown_camera_lifts_the_fog_off_a_body_in_its_range_and_only_while_it_lies() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();
    let target = scene
        .bodies()
        .find(|(index, placement)| {
            placement.team != squad::PLAYER_TEAM
                && !scene.is_gone(*index)
                && unseen_by_squad(&scene, *index)
                && scene.fog_hides_body(*index)
        })
        .map(|(index, _)| index)
        .expect("h_house has a foreign body the squad does not see");
    let at = scene.body(target).position;

    // Камера чужой команды и камера вдали — тело остаётся в тумане.
    scene.place_camera(at, &shield_charge(3, 5.0), "enemy-side-not-ours");
    scene.place_camera(
        [at[0] + 500.0, at[1], at[2]],
        &shield_charge(3, 5.0),
        squad::PLAYER_TEAM,
    );
    scene.debug_observe_squad_sight();
    assert!(
        scene.fog_hides_body(target),
        "ни чужая камера, ни камера вне радиуса тумана не снимают"
    );

    // Своя камера у тела: тело видно команде.
    scene.place_camera(
        [at[0] + 0.5, at[1], at[2]],
        &shield_charge(3, 5.0),
        squad::PLAYER_TEAM,
    );
    scene.debug_observe_squad_sight();
    assert!(
        !scene.fog_hides_body(target),
        "камера команды в радиусе показывает тело"
    );
}

/// Цилиндр обзора камеры — строго по горизонтали: `range² > dx² + dy²`, равенство уже мимо; своих камера не видит.
#[test]
fn a_camera_reaches_strictly_inside_its_range_and_skips_its_own_side() {
    let camera = crate::logic::shield::ThrownCamera {
        position: [0.0, 0.0, 0.0],
        turns_left: 3,
        range: 5.0,
        effect: String::new(),
        team: "player".to_owned(),
        visual: 0_u8,
    };
    assert!(camera.reaches([4.9, 0.0, 30.0]), "высота не считается");
    assert!(!camera.reaches([5.0, 0.0, 0.0]), "ровно на радиусе — мимо");
    assert!(camera.reaches([3.0, 3.9, 0.0]));
    assert!(!camera.watches("player"));
    assert!(camera.watches("police"));
}

/// Стоящие щиты и камеры переживают сейв: куски пулов (`sub_52E0C0`, `sub_52D280`) кладутся в свежую сцену, щит стоит там же, с теми же ходами и держит пулю; эффект и зацикленный звук заведены заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn standing_shields_and_cameras_survive_a_save_and_still_catch_bullets() {
    let mut before = real_h_house();
    before.place_shield([10.0, 10.0, 1.0], &shield_charge(3, 2.0));
    before.place_shield([20.0, 10.0, 1.0], &shield_charge(2, 1.0));
    before.tick_shields();
    before.place_camera([5.0, 5.0, 1.0], &shield_charge(7, 4.0), squad::PLAYER_TEAM);
    let (shields, cameras) = before.saved_shield_pools();
    assert_eq!(shields.len(), 2);
    assert_eq!(cameras.len(), 1);

    // Через файл: формат bincode, тот же, что у настоящего сейва.
    let bytes = bincode::serialize(&(shields.clone(), cameras.clone())).expect("encode");
    let (shields_back, cameras_back): (
        Vec<crate::logic::saves::SaveShield>,
        Vec<crate::logic::saves::SaveThrownCamera>,
    ) = bincode::deserialize(&bytes).expect("decode");
    assert_eq!(shields_back, shields);
    assert_eq!(cameras_back, cameras);

    let mut after = real_h_house();
    assert!(after.debug_shields().is_empty() && after.debug_cameras().is_empty());
    after.restore_shield_pools(Some(&shields_back), Some(&cameras_back));
    assert_eq!(after.debug_shields(), before.debug_shields());
    assert_eq!(after.debug_cameras(), before.debug_cameras());
    assert_eq!(
        after.debug_shields()[0].1,
        2,
        "оставшиеся ходы, а не заряд из таблицы"
    );
    assert!(
        after.audio.effects.live_systems().contains(&"spc_shield"),
        "эффект щита заведён заново"
    );
    assert_eq!(
        after.audio.sound.loop_count(),
        3,
        "по зацикленному звуку на запись"
    );

    // Пуля сквозь восстановленный щит ловится так же, как сквозь только что поставленный.
    let muzzle = [0.0, 10.0, 1.5];
    let aim = [30.0, 10.0, 1.5];
    assert!(before.shield_catching(muzzle, aim).is_some(), "контроль");
    assert!(after.shield_catching(muzzle, aim).is_some());
    // Загрузка заменяет пулы, а не дописывает.
    after.restore_shield_pools(Some(&shields_back), Some(&cameras_back));
    assert_eq!(after.debug_shields().len(), 2);
    assert_eq!(after.debug_cameras().len(), 1);
    assert_eq!(after.audio.sound.loop_count(), 3);
}

/// Звук щита: пока щит стоит, его зацикленный эффект звучит (`SndMov`, `Sound File effects/shield`); щит ушёл — звук снят вместе с эффектом.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_standing_shield_holds_its_looping_sound_until_it_expires() {
    let mut scene = real_h_house();
    assert_eq!(scene.audio.sound.loop_count(), 0);
    scene.place_shield([10.0, 10.0, 1.0], &shield_charge(2, 1.0));
    assert_eq!(
        scene.audio.sound.loop_count(),
        1,
        "щит запросил зацикленный звук"
    );
    scene.tick_shields();
    assert_eq!(scene.audio.sound.loop_count(), 1, "стоит — звучит");
    scene.tick_shields();
    assert_eq!(scene.audio.sound.loop_count(), 0, "ушёл — звук снят");
}

/// Горящая земля переживает сейв (`logic_risk_area`, `sub_52DDE0`): те же клетки горят с тем же уроном и теми же оставшимися ходами; вдобавок эффект огня заведён заново.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn burning_ground_survives_a_save_with_its_turns_and_damage() {
    let mut before = real_h_house();
    let anchor = before
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    let centre = before.world.grid.as_ref().expect("grid").hexes[anchor].center;
    let lit = before.debug_ignite_ground(centre, 4.0, 10.0);
    assert!(lit > 0, "предусловие: что-то загорелось");
    before.audio.effects.risk_site_tick();
    let saved = before.audio.effects.saved_ground_fires();
    assert_eq!(saved.len(), lit);
    assert!(
        saved.iter().all(|fire| fire.turns == 2),
        "один ход уже прошёл"
    );

    let bytes = bincode::serialize(&saved).expect("encode");
    let saved: Vec<crate::logic::saves::SaveGroundFire> =
        bincode::deserialize(&bytes).expect("decode");

    let mut after = real_h_house();
    assert!(after.debug_burning_cells().is_empty());
    let now = after.world.clock_seconds;
    after
        .audio
        .effects
        .restore_ground_fires(&after.audio.effect_table, &saved, now);
    assert_eq!(after.debug_burning_cells(), before.debug_burning_cells());
    for cell in before.debug_burning_cells() {
        assert_eq!(after.debug_fire_amount_at(cell), Some(10.0));
    }
    assert_eq!(after.audio.effects.saved_ground_fires(), saved);
    // Дальше горит ровно оставшееся: два тика до нуля (горит), третий (-1) гасит.
    after.audio.effects.risk_site_tick();
    after.audio.effects.risk_site_tick();
    assert!(!after.debug_burning_cells().is_empty());
    after.audio.effects.risk_site_tick();
    assert!(after.debug_burning_cells().is_empty());
}
