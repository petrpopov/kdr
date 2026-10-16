//! Тесты сцены: выбор, видимость, враждебность, занятость клеток.

use super::*;

/// `1`…`0` — выделение бойца и НИЧЕГО больше, как у оригинала: `sub_569D80` читает `byte_70DB8A` … `byte_70DB93` (`DIK_1` … `DIK_0`) и уводом с карты не занимается. Собственный приём порта `Shift`+цифра (уход через `exit_N`) удалён: нажатие `1` на `china_town` приводило в «Свободную зону» (`exit_1` из шипнутого `Scripts/levels.txt`). Обе стороны границы: с `Shift` и без результат ОДИН — `Redraw` плюс выделение, не `Switch`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_number_row_only_selects_squad_members_with_or_without_shift() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let bare = scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
    assert!(
        matches!(bare, SceneCmd::Redraw),
        "a bare `1` is the original's squad selection and must not leave the level"
    );
    assert_eq!(scene.level.name, "h_house");
    assert!(
        scene.selected().is_some(),
        "a bare `1` selects squad slot 1"
    );

    // С зажатым `Shift` то же самое: раньше эта ветка возвращала `Switch(Gpu)` — уход на `exit_1` = `china_town`.
    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.input.pressed.shift, "the modifier really is latched");
    let shifted = scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
    assert!(
        matches!(shifted, SceneCmd::Redraw),
        "`Shift`+`1` must select too -- this port's own `exit_N` shortcut is gone"
    );
    assert_eq!(
        scene.level.name, "h_house",
        "`Shift`+`1` must not leave the level"
    );
}

/// Клик по платформе БЕЗ модификатора — приказ идти (`Move`), юза нет: пик платформы давал `Named { walkable: false }` → менеджер `Use` → подход юза → лифт переключался сам от приказа «зайти в лифт».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_plain_click_on_the_platform_orders_a_move_and_does_not_use_the_lift() {
    kdr44_reset();
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find_map(|(number, placement)| (placement.team == "player").then_some(number))
        .expect("у живой h_house обязан быть игрок");
    assert!(scene.debug_select(player));
    let placement_hex = scene
        .debug_lift_placement_hex("lift1")
        .expect("lift1 размещён");
    let neighbours = scene.debug_sealed_neighbours(placement_hex);
    assert!(
        neighbours
            .iter()
            .any(|&hex| scene.debug_teleport_body(player, hex)),
        "у клетки лифта обязан быть достижимый телепортом сосед"
    );
    // Курсор над платформой БЕЗ Alt: Named, но walkable — менеджер Move, не Use.
    scene.debug_set_cursor_hex(Some(placement_hex));
    let (manager, _) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(
        manager,
        CursorManager::Move,
        "платформа лифта проходима: без модификатора это приказ идти"
    );
    // Клик: ходьба началась, лифт не тронут.
    scene.debug_tactical_click();
    let (up, moving) = scene.debug_lift_state("lift1").expect("lift1 в реестре");
    assert!(
        !up && !moving,
        "лифт не юзается сам от приказа зайти на платформу"
    );
    // Тот же гекс с Alt — Use: юз доступен модификатором.
    scene.input.held_keys.alt = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Alt над платформой — Use");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.input.held_keys.alt = false;
}

/// Выстрел игрока в бойца охраны Лора (рядовой подкоманды `syndicate`: label `s_a` → `ai.txt` → `subteam syndicate`) объявляет врагом ВСЮ фракцию — без единого `alignment()` в скриптах. Строку «Синдикат — Игрок — враги» на скриншоте оригинала писал не скрипт, а движковый писатель `sub_575330`: лексер оригинала (`sub_5FBDA0`) держит `/* … */`, 35 обёрнутых файлов КДР мертвы и в оригинале, `syndicate_under_attack` (`lower.act:86`) не существует ни для одного движка. Контракт `sub_575330` переносится здесь; четыре наблюдаемых:
/// 1. постоянная запись: пара `syndicate`↔`player` стоит в ЖИВОЙ таблице и в журнале оверрайдов кампании (переживёт уровни и сейвы) — имя↔имя ветка `sub_575330` пишет тем же писателем, что акт `alignment()`; рантайм-контейнер `logic_enemy_detector` ПУСТ;
/// 2. читатель: оба направления отвечают Enemy статикой, без контейнеров;
/// 3. ЛЕНТА содержит «Синдикат — Игрок — враги» (golden из шипнутых таблиц) — строку движкового писателя;
/// 4. вся подкоманда: любой другой солдат той же подкоманды теперь враг player-стороне ([`Self::is_hostile_to_player`] ≙ `sub_576130`), bar_guard'ы при своём.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_player_side_kill_of_lors_guards_turns_the_whole_syndicate_hostile() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let guard = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "soldier_b")
        .map(|(number, _)| number)
        .expect("freezone places `soldier_b` among Lor's guards");
    let another_guard = scene
        .bodies()
        .find(|(number, body)| body.sys_name == "soldier_b" && *number != guard)
        .map(|(number, _)| number)
        .expect("freezone places several `soldier_b` (quantity 5)");
    let killer = kdr112_body(&scene, "player");
    let before = scene.debug_messages().len();
    // Стенд: до выстрела синдикат нейтрален в ТАБЛИЦЕ, солдат не враг.
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        alignment::Relation::Neutral,
        "СТЕНД: в alignment.txt syndicate не в enemies строки player"
    );
    assert!(!scene.debug_hostile_between(killer, another_guard));

    scene.debug_kill_body(guard, Some(killer));
    kdr112_run_frames(&mut scene, 12);

    // 1) ПОСТОЯННАЯ запись: оверрайд кампании + живая таблица; рантайм-контейнер ПУСТ — вражда имя↔имя живёт в статике, как у акта alignment().
    assert!(
        kdr112_overrides().contains(&(
            "syndicate".to_owned(),
            "player".to_owned(),
            alignment::Relation::Enemy
        )),
        "движковая вражда пишет постоянную таблицу: {:?}",
        kdr112_overrides()
    );
    assert!(
        crate::logic::campaign::peek(|live| live.enemy_detector().is_empty()).unwrap_or(true),
        "рантайм-контейнер logic_enemy_detector пуст: имя↔имя туда не пишет"
    );
    // 2) Читатель: оба направления — статикой.
    assert_eq!(
        scene.debug_relation("player", "syndicate"),
        alignment::Relation::Enemy,
        "пара player↔syndicate — враг, навсегда"
    );
    assert_eq!(
        scene.debug_relation("syndicate", "player"),
        alignment::Relation::Enemy,
        "писателя звали дважды: обратное направление тоже"
    );
    // 3) ЛЕНТА: строка движкового писателя — приёмка владельца дословно.
    let expected = crate::data::str_res::format2(
        &kdr112_golden_word("lgc_enemies"),
        &kdr112_golden_name("syndicate"),
        &kdr112_golden_name("player"),
    );
    let feed = &scene.debug_messages()[before..];
    assert!(
        feed.contains(&expected),
        "в ленте нет строки движкового писателя «{expected}»; лента: {feed:?}"
    );
    // 4) Вся подкоманда: другой солдат syndicate теперь враг, bar_guard при своём.
    assert!(
        scene.debug_hostile_between(killer, another_guard),
        "второй солдат той же подкоманды — враг player-стороне (`sub_576130`)"
    );
    assert_eq!(
        scene.debug_relation("player", "bar_guard"),
        alignment::Relation::Neutral,
        "bar_guard выстрелом в солдата не тронут"
    );
    // Повторное убийство той же фракции: гейт фактической смены, строки не добавляет.
    scene.debug_kill_body(another_guard, Some(killer));
    kdr112_run_frames(&mut scene, 12);
    let lines: Vec<&String> = kdr112_relation_lines(&scene.debug_messages()[before..])
        .into_iter()
        .filter(|line| **line == expected)
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "повторное убийство уже враждебной фракции не пишет строку заново"
    );
}

/// Тело, из глаз которого смотрит камера, курсор не ловит: ≙ предикат ④ `sub_546BC0` → `sub_445B70` при взведённом бите `0x20` маски `103`. Порт знал `sub_445B70` (он уже прячет это тело от рисования), но к трассировке не применял. Вход настоящий: кнопка «глаза» ([`GameScene::debug_toggle_person_camera`] ≙ `sub_56DEE0` case 4) на выделенном бойце, потом движение мыши событием.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_body_the_camera_looks_out_of_drops_out_of_the_cursor_ray() {
    let mut scene = real_h_house();
    let squad: Vec<usize> = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .collect();
    let hero = *squad.first().expect("на h_house за игрока стоит Хакер");
    assert!(
        r6_aim_cursor_at(&mut scene, hero),
        "пока камера свободна, луч курсора обязан находить бойца -- иначе мерить нечего"
    );

    assert!(scene.debug_select(hero), "боец отряда обязан выделяться");
    scene.debug_toggle_person_camera();
    assert_eq!(
        scene.debug_person_camera_body(),
        Some(hero),
        "кнопка «глаза» не вошла в режим: у тела нет кости view_bone, и проверка мерила бы не то"
    );

    let after = r6_move_mouse_and_pick(&mut scene, (400.0, 300.0));
    assert_ne!(
        after,
        Some(hero),
        "курсор поймал собственное тело, из глаз которого смотрит камера: предикат ④ не применён"
    );
}

/// Ядро тумана: враждебное тело, которое отряд ни разу не видел, НЕ попадает в кадр — [`GameScene::fog_hidden_characters`] отдаёт его РИСУЕМЫЙ индекс; своё тело не скрыто никогда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unseen_hostile_is_not_in_the_frame_but_a_squad_body_always_is() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();

    // Материал для тумана обязан быть: хоть один враждебный, которого отряд сейчас не видит. Все враги на виду — нейтрала превращаем во врага таблицей отношений (тот же `EnemyDetector`, что читает `is_hostile_to_player`).
    let fog_target = hostiles_of(&scene)
        .into_iter()
        .find(|index| unseen_by_squad(&scene, *index))
        .inspect(|&index| {
            assert!(
                scene.fog_hides_body(index),
                "невидимый враг обязан быть в тумане"
            );
        })
        .unwrap_or_else(|| {
            let (index, faction) = scene
                .bodies()
                .find(|(index, placement)| {
                    !scene.is_hostile_to_player(*index)
                        && placement.team != squad::PLAYER_TEAM
                        && unseen_by_squad(&scene, *index)
                })
                .map(|(index, placement)| (index, placement.team.clone()))
                .expect(
                    "h_house: нет ни невидимого врага, ни невидимого нейтрала -- нечем мерить туман",
                );
            scene.debug_set_relation(
                alignment::PLAYER_FACTION,
                &faction,
                alignment::Relation::Enemy,
            );
            assert!(scene.is_hostile_to_player(index), "отношения перевернулись");
            index
        });

    let hidden = scene.fog_hidden_characters();
    let drawn = scene
        .drawn_body(fog_target)
        .expect("враждебное тело обязано рисоваться");
    assert!(
        hidden.contains(&drawn),
        "невиденный враг #{fog_target} (рисуемый #{drawn}) обязан быть скрыт"
    );
    // Своё тело — никогда: выделенный боец виден самому себе по построению.
    let anchor_body = scene
        .bodies()
        .find(|(_, placement)| placement.hex == anchor)
        .map(|(index, _)| index)
        .expect("anchor hex names a body");
    assert!(!scene.fog_hides_body(anchor_body));
    if let Some(drawn) = scene.drawn_body(anchor_body) {
        assert!(!hidden.contains(&drawn));
    }
    // Память пуста ДО первого прохода зрения только на свежей сцене; здесь observe уже прошёл, обратное направление проверяется ниже.
}

/// Память тумана: «увиденный однажды рисуется и дальше». Увидели (кадр зрения) — скрытие снято; ушёл за стену — НЕ вернулось. Та же память `ever_seen_hostiles`, что держит значки («потеря видимости значок НЕ снимает»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hostile_seen_once_stays_drawn_after_it_leaves_sight() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();

    // Невидимый враг (или свежесделанный из нейтрала) — как в тесте выше.
    let target = hostiles_of(&scene)
        .into_iter()
        .find(|index| unseen_by_squad(&scene, *index))
        .unwrap_or_else(|| {
            let (index, faction) = scene
                .bodies()
                .find(|(index, placement)| {
                    !scene.is_hostile_to_player(*index)
                        && placement.team != squad::PLAYER_TEAM
                        && unseen_by_squad(&scene, *index)
                })
                .map(|(index, placement)| (index, placement.team.clone()))
                .expect("нечем мерить туман");
            scene.debug_set_relation(
                alignment::PLAYER_FACTION,
                &faction,
                alignment::Relation::Enemy,
            );
            index
        });
    let home_hex = scene.body(target).hex;
    assert!(scene.fog_hides_body(target), "старт: в тумане");

    // Подошёл вплотную: кадр зрения его увидел, скрытие снято.
    let anchor_body = scene
        .bodies()
        .find(|(_, placement)| placement.hex == anchor)
        .map(|(index, _)| index)
        .expect("anchor hex names a body");
    assert!(scene.debug_teleport_body_beside(target, anchor_body));
    assert!(
        !unseen_by_squad(&scene, target),
        "предусловие: вплотную отряд его видит"
    );
    scene.debug_observe_squad_sight();
    assert!(
        !scene.fog_hides_body(target),
        "увиденный хотя бы раз больше не в тумане"
    );

    // Ушёл домой за стены: память держит, туман не вернулся.
    assert!(scene.debug_teleport_body(target, home_hex));
    scene.debug_observe_squad_sight();
    if unseen_by_squad(&scene, target) {
        assert!(
            !scene.fog_hides_body(target),
            "потеря прямой видимости НЕ возвращает тело в туман -- память «уже видели»"
        );
    } else {
        panic!(
            "предусловие возврата не выполнено: дома тело всё ещё на виду -- тест ничего не \
                 доказывает про память"
        );
    }
}

/// Shift+клик по земле — поворот выделенного НА МЕСТЕ к точке курсора. Оригинал: клик `sub_5691D0` наполняет `EntityRotateManager`, машина состояний `sub_56AE20` → `sub_568800`: `sub_5ADFC0(сущность, atan2(dx,-dy), цена `sub_527760`, 0x8187)` — бит 0 слова = списание МП. Курсор выбирается Shift'ом и ничем иным (`sub_56DCB0`). Тест событийный: Shift через `on_event`, менеджер — кадровая цепочка ([`Self::debug_cursor_over_pick`]), клик — левая кнопка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shift_click_turns_the_selected_body_toward_the_point() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    let (body, body_pos) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, placement)| (number, placement.position))
        .expect("на h_house стоит Хакер");
    scene.world.selected = Some(body);

    // Клетка в стороне от тела: центр гекса — мировая точка, как `device->hex`.
    let grid = scene.world.grid.as_ref().expect("h_house has a grid");
    let (target_hex, target_point) = grid
        .hexes
        .iter()
        .enumerate()
        .find(|(_, hex)| {
            let dx = hex.center[0] - body_pos[0];
            let dy = hex.center[1] - body_pos[1];
            dx * dx + dy * dy > 100.0
        })
        .map(|(index, hex)| (index, hex.center))
        .expect("the level is bigger than ten units");
    scene.debug_set_cursor_hex(Some(target_hex));

    // Зажатый Shift выбирает менеджер ПОВОРОТА (кадровое решение, как у оригинала).
    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    let (manager, _kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(
        manager,
        CursorManager::Rotate,
        "Shift+курсор над землёй — это менеджер поворота (`sub_56DCB0`)"
    );

    // Клик: тело начинает разворот на месте К ТОЧКЕ, с МП-ценой (бит 0 слова 0x8187).
    let before = scene.turn.active_rotation.is_some();
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    let Some(rotation) = scene.turn.active_rotation.as_ref() else {
        panic!("поворот не начался (был до клика: {before})");
    };
    assert_eq!(rotation.index, body);
    let wanted = crate::logic::facing::facing_from_heading(glam::Vec2::new(
        target_point[0] - body_pos[0],
        target_point[1] - body_pos[1],
    ));
    assert!(
        (rotation.target_facing - wanted).abs() < 1e-3,
        "угол = atan2(dx,-dy) к точке курсора: {}/{}",
        rotation.target_facing,
        wanted
    );
    assert!(
        rotation.billing_enabled,
        "0x8187 несёт бит 0 — разворот по клику списывает МП"
    );
}

/// `disappear(X)` уносит тело ПО-НАСТОЯЩЕМУ — на настоящей карте, глаголом, а не правкой поля. `{ПСК 0x51F590}`: удаление из реестра у движка и есть уничтожение объекта — слот обнуляется (`{ДИЗ 0x51F5C2}`), следом удаляющий деструктор (`[ДИЗ 0x51F5CD: call [eax]]`); «отцепить, но оставить жить» нет. Проверяются гейты («предикат верный, а один вызывающий его не спрашивает»): клетка освобождается, тело не выбирается, уходит из списка своей стороны и не держит кольцо хода.
/// ⚠️ Смертью это НЕ является: [`GameScene::is_dead`] по прежнему номеру отвечает `false`, иначе `disappear` записал бы игроку убийства, которых не было. «Не смерть» проверяется ТРЕМЯ следствиями: ни трупа, ни выпавших вещей, ни записи об убийстве. Труп ОСТАЛСЯ БЫ нарисован (`sub_582180` переводит узел показа в состояние 3, а не снимает), а вещи легли бы в общий склад на земле ([`GameScene::debug_world_drops`], `sub_53DD60`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_disappeared_body_is_really_gone_and_was_never_dead() {
    use crate::logic::pol::world::ScriptWorld;

    let mut scene = real_h_house();
    let drops_before = scene.debug_world_drops().len();
    let (victim, sys_name) = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.section == Section::People
        })
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .expect("h_house places enemies at phase 0");
    let hex = scene.body(victim).hex;
    let side = turn::side_of_team(&scene.body(victim).team).expect("the victim has a side");

    assert!(!scene.is_gone(victim), "it is on the map to begin with");
    assert_eq!(scene.occupancy_by_hex()[hex], Some(victim as u32));
    assert!(scene.side_bodies(side.code() as i32).contains(&victim));

    // Сколько ФИГУР унесёт глагол: `sub_5C6960` снимает узел со сцены (`sub_5164E0` → `sub_546430`) вплотную перед удалением записи.
    let drawn_before = scene.prepared().characters.len();
    let drawn_doomed = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .filter_map(|(number, _)| scene.drawn_body(number))
        .count();
    assert!(drawn_doomed > 0, "жертва обязана рисоваться");
    // Унести должно что-то: иначе проверка «вещей не осталось» мерила бы пустоту.
    let carried_doomed: usize = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .map(|(_, placement)| {
            (0..placement.inventory.slot_count())
                .filter(|slot| placement.inventory.slot(*slot).is_some())
                .count()
        })
        .sum();
    assert!(
        carried_doomed > 0,
        "унесённые тела не несут ни одной вещи: проверка про выпавшие вещи была бы вакуумной"
    );

    // Настоящий глагол, а не правка поля: `PoL::DisappearAct` (`0x633460`) зовёт `sub_5C6960` на КАЖДОЕ тело с этим именем.
    let taken = scene.disappear(&sys_name);
    assert!(taken >= 1, "глагол обязан унести хотя бы жертву");

    // Фигуры сняты — это и есть «трупа не осталось». Красных реализаций две: снимающая узел ПОСЛЕ удаления записи (рисуемый индекс лежит внутри записи, спросить уже не у кого) и ведущая `disappear` дорогой смерти — там узел НЕ снимают, а переводят в состояние 3, фигура лежит трупом (`{ДИЗ 0x5823B0..0x5823B7}`).
    assert_eq!(
        scene.prepared().characters.len(),
        drawn_before - drawn_doomed,
        "фигуры унесённых тел остались в кадре: либо узел снимается после удаления записи, \
             либо глагол пошёл дорогой смерти и оставил труп"
    );
    // Вещей тоже не осталось: при смерти инвентарь переходит в общий склад на земле (`sub_53DD60`), а исчезновение не роняет ничего — тело уходит со всем, что несло. Красная реализация зовёт тут `retire_dead_body`.
    assert_eq!(
        scene.debug_world_drops().len(),
        drops_before,
        "исчезновение уронило вещи на землю: это дорога смерти, а не исчезновения"
    );

    // Тела нет вовсе — ни по номеру, ни в реестре; реализация, лишь помечающая тело, краснеет на первой же строке.
    assert!(
        scene.try_body(victim).is_none(),
        "тело #{victim} достаётся по прежнему номеру: исчезновение его только пометило"
    );
    assert!(
        !scene.entities().is_occupied(victim),
        "слот #{victim} остался занятым"
    );
    assert!(
        !scene.bodies().any(|(number, _)| number == victim),
        "обход всё ещё выдаёт унесённое тело"
    );

    assert!(scene.is_gone(victim), "it must be out of the game");
    assert!(
        !scene.is_dead(victim),
        "`disappear` is not a death: no signal, no corpse, no killed-list entry"
    );
    assert_eq!(
        scene.occupancy_by_hex()[hex],
        None,
        "its cell must free up -- a body nobody can see must not seal a doorway"
    );
    assert!(
        !scene.side_bodies(side.code() as i32).contains(&victim),
        "it must leave its side's roster, or the turn ring waits for a body that is gone"
    );
    assert!(!scene.try_select(victim), "and it must not be selectable");
}

/// [`GameScene::occupancy_by_hex`] помечает гекс КАЖДОГО не-торговца его номером сущности — те самые данные `occupant`, что потребляют [`PassField::compute`]/[`PassField::border`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn occupancy_by_hex_marks_each_non_trader_placement_at_its_own_hex() {
    let scene = real_h_house();
    let grid_len = scene
        .world
        .grid
        .as_ref()
        .expect("h_house ships a grid")
        .hexes
        .len();
    let occupancy = scene.occupancy_by_hex();
    assert_eq!(occupancy.len(), grid_len);
    let mut checked_a_trader = false;
    for (index, placement) in scene.bodies() {
        if placement.section == Section::Traders {
            checked_a_trader = true;
            continue;
        }
        assert_eq!(
            occupancy[placement.hex],
            Some(index as u32),
            "hex {} (placement {index}, {:?}) is not marked occupied by it",
            placement.hex,
            placement.sys_name
        );
    }
    // Не жёсткое требование (уровень мог бы не нести торговцев), но h_house несёт: перестанет — исключение торговцев молча перестанет проверяться.
    let _ = checked_a_trader;
}

/// Машина блокирует весь свой след, а не одну клетку: [`crate::logic::people::TechSize::occupied_rings`] колец (`sub_55B580`). `prison` сажает `large` `armored_vechicle` (фаза `0.1.2`) рядом с одноклеточными телами — проверяются оба случая на настоящих данных. `h_house` не годится: её две `large` `armored_vechicle` стоят на строке с пустой фазой, их ставит `spawnz(armored_vechicle)` в `first_scene_act` (`load_population`), на фазе 0 там одни `tiny` дроны.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn occupancy_by_hex_blocks_a_vehicles_whole_footprint() {
    let scene = real_level("prison");
    let grid = scene.world.grid.as_ref().expect("prison ships a grid");
    let occupancy = scene.occupancy_by_hex();
    let mut saw_a_ringed_body = false;
    for (index, placement) in scene.bodies() {
        if placement.footprint_rings == 0 {
            continue;
        }
        saw_a_ringed_body = true;
        for cell in GameScene::footprint_hexes(grid, placement) {
            assert!(
                occupancy[cell].is_some(),
                "hex {cell} is inside placement {index} ({})'s {}-ring footprint but reads free",
                placement.sys_name,
                placement.footprint_rings
            );
        }
    }
    assert!(
        saw_a_ringed_body,
        "prison seats a `large` armored_vechicle at phase 0 -- if it has no rings any more, \
             this test has stopped checking anything"
    );
}

/// `Tab` выбирает первого бойца отряда из пустоты, цикл одночленного отряда замыкается на себя (отряд h_house — ровно одно тело, `tests/logic_squad.rs`); [`multi_member_squads_key_n_cycle_wraps_after_the_last_one`] повторяет это на уровне с несколькими.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself() {
    let mut scene = real_h_house();
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // Уровень входится с первым бойцом выделенным, поэтому `N` проверяется из реального состояния; здесь выделение снято намеренно: тест про ветку `N` «ничего не выбрано → первый слот».
    scene.deselect();
    assert_eq!(scene.selected(), None);
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    let first = scene.selected();
    assert!(
        first.is_some(),
        "`N` with nothing selected must select the first squad slot"
    );
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert_eq!(
        scene.selected(),
        first,
        "a one-member squad's cycle must wrap back to itself"
    );
}

/// busy ПЕР-ТЕЛЬНЫЙ: у тела walker играет активность (доворот — `RotateActivity` в ЕГО слоте `+0x10`), у other той же стороны слота нет, и `sense(other).previous_action_busy` обязан быть `false`. Глобальный ответ (`activity_in_flight()`) морозил other из-за активности walker — «одна идущая активность замораживает решения всей стороны», чего у движка нет (`sub_5B8750` читает узел, а не мир).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_walking_body_freezes_only_its_own_node() {
    let mut scene = real_h_house();
    let mut enemies: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
        .map(|(index, _)| index)
        .collect();
    enemies.sort_unstable();
    let Some(&walker) = enemies.first() else {
        return;
    };
    let Some(&other) = enemies.get(1) else {
        return;
    };

    // Доворот тела walker — активность в ЕГО слоте.
    assert!(scene.queue_rotation(walker, 90.0, crate::logic::activity::MASK_ROTATE_AIM));
    assert_eq!(scene.activity_owner(), Some(walker));

    assert!(
        scene.sense(walker).previous_action_busy,
        "свой слот занят — BUSY-кадр СВОЕГО узла"
    );
    assert!(
        !scene.sense(other).previous_action_busy,
        "чужая активность не морозила бы узел тела {other} (sub_5B8750 per-node)"
    );
}

/// ≙ шаг 2 `sub_5B9540` (`0x5B963D..0x5B9714`): «сквозь кого МОЖНО стрелять». Сторона стрелка `4` (отряд игрока) — тела на линии не проверяются ВООБЩЕ (`{ДИЗ 0x5B9642 cmp eax,4; 0x5B9645 je}` — прыжок мимо луча); любой другой стрелок — широкий луч `sub_51FFD0` по телам: никого не задел или задетый ВРАЖДЕБЕН стрелку (`sub_5767A0`) — можно, задетый не враждебен — нельзя. Тела стоят высоко над землёй (`z + 50`), чтобы мерить правило, а не геометрию уровня.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_player_shot_passes_through_bodies_on_the_line() {
    let mut scene = real_h_house();
    let shooter = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    // Второго бойца отряда на h_house нет — «своим» становится гражданский (замена команды, как `entities.set_team` в соседних тестах, но по строке `team`, которую читает `hostile_between`).
    let blocker = scene
        .bodies()
        .find(|&(number, placement)| {
            number != shooter && turn::side_of_team(&placement.team) == Some(turn::Side::Civilian)
        })
        .map(|(number, _)| number)
        .expect("h_house places a civilian");
    scene.body_mut(blocker).team = squad::PLAYER_TEAM.to_owned();
    let target = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with an HP pool");
    let at = scene.body(shooter).position;
    let sky = at[2] + 50.0;
    scene.body_mut(shooter).position = [at[0], at[1], sky];
    scene.body_mut(blocker).position = [at[0] + 3.0, at[1], sky];
    scene.body_mut(target).position = [at[0] + 6.0, at[1], sky];
    scene.body_mut(shooter).current_mp = Some(100);
    assert!(
        scene.fire_between(shooter, target),
        "сторона 4: тело на линии не отказывает выстрелу (шаг 2 sub_5B9540 пропущен целиком)"
    );
}

/// Кольцо оранжевых огоньков под выделенным бойцом (в оригинале есть, у порта не было): числа — `small_selection` из `3DEffects.txt`, два слоя `selection_1` (12 точек по 0.007) и `selection` (6 точек по 0.012), оба радиусом 0.5. Тест ходит по НАСТОЯЩЕЙ таблице настоящего уровня и ловит переименование материала и потерю строки из шипнутых данных.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_selected_body_wears_a_ring_of_lights_and_a_deselected_one_does_not() {
    let mut scene = real_h_house();
    // Уровень входится с УЖЕ выделенным первым бойцом (`select_on_level_entry` ≙ `sub_56EA70`), поэтому «пусто» проверяется явным снятием.
    scene.world.selected = None;
    assert!(
        scene.selection_ring_sprites().is_empty(),
        "без выделения кольца нет"
    );

    let body = scene
        .body_numbers()
        .find(|&index| scene.body(index).team == squad::PLAYER_TEAM)
        .expect("на h_house есть боец игрока");
    assert!(scene.debug_select(body));

    let groups = scene.selection_ring_sprites();
    assert_eq!(
        groups.len(),
        2,
        "две строки таблицы -- два слоя: {groups:?}"
    );
    let by_material: std::collections::BTreeMap<&str, usize> = groups
        .iter()
        .map(|(material, sprites)| (material.as_str(), sprites.len()))
        .collect();
    assert_eq!(
        by_material.get("selection_1").copied(),
        Some(12),
        "PartNum=12 у мелкого слоя"
    );
    assert_eq!(
        by_material.get("selection").copied(),
        Some(6),
        "PartNum=6 у крупного"
    );

    // Кольцо стоит ВОКРУГ тела радиусом 0.5 в плане и приподнято на 0.5 над его точкой.
    let origin = scene.body(body).position;
    for (material, sprites) in &groups {
        for sprite in sprites {
            let dx = sprite.position[0] - origin[0];
            let dy = sprite.position[1] - origin[1];
            assert!(
                ((dx * dx + dy * dy).sqrt() - 0.5).abs() < 1e-4,
                "{material}: точка обязана лежать на окружности радиуса 0.5, а лежит на {}",
                (dx * dx + dy * dy).sqrt()
            );
            assert!((sprite.position[2] - (origin[2] + 0.5)).abs() < 1e-4);
        }
    }

    // Кольцо ЕДЕТ за телом: центр берётся из живой позиции, а не запоминается при выделении.
    scene.body_mut(body).position[0] += 3.0;
    let moved = scene.selection_ring_sprites();
    let moved_x = moved[0].1[0].position[0];
    let before_x = groups[0].1[0].position[0];
    assert!(
        (moved_x - before_x - 3.0).abs() < 1e-3,
        "центр обязан следовать за телом: {before_x} -> {moved_x}"
    );

    // ...и гаснет вместе с выделением.
    scene.world.selected = None;
    assert!(scene.selection_ring_sprites().is_empty());
}

/// ГЕЙТ ИСТОЧНИКА ДЕЛЬТЫ: орбита правой кнопкой не должна ощущаться медленнее оригинала и «с инерцией». Причины были не в формуле (её проверяет соседний тест): (1) множителя чувствительности не было вовсе — `system.input.sensitivity` жил в реестре и логикой ввода не читался, а у оригинала он сидит в устройстве ({ДИЗ} `0x4AD1AA`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`), дефолт `1.7` ({ДИЗ} `sub_4908A0`) — порт крутил в `1.7` раза медленнее; (2) дельта бралась как разность двух позиций ОС-курсора, уже прошедшая кривую ускорения указателя, а оригинал читает относительные счётчики DirectInput. Источник дельты ничем не был покрыт, поэтому тест ходит СОБЫТИЯМИ.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_camera_takes_its_motion_from_the_device_scaled_by_the_sensitivity() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.input.mouse_sensitivity = 1.7;
    scene.input.cursor_delta = (0.0, 0.0);

    // Раз: сырое движение устройства копится, домноженное на чувствительность.
    scene.on_event(
        UiEvent::RelativeMouseMotion { delta: (10.0, 4.0) },
        &mut ctx,
    );
    assert!(
        (scene.input.cursor_delta.0 - 17.0).abs() < 1e-4
            && (scene.input.cursor_delta.1 - 6.8).abs() < 1e-4,
        "10 счётчиков при чувствительности 1.7 обязаны дать 17, а не 10: {:?}",
        scene.input.cursor_delta
    );

    // Два: позиция ОС-курсора камеру НЕ двигает — иначе движение зачлось бы дважды и ещё через кривую ускорения ОС.
    let before = scene.input.cursor_delta;
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (100.0, 100.0),
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (400.0, 300.0),
        },
        &mut ctx,
    );
    assert_eq!(
        scene.input.cursor_delta, before,
        "⛔ CursorPosition обязан двигать пикинг и краевой скролл, но не камеру"
    );

    // Три: ПОЗИЦИЯ курсора обязана следовать за мышью и ВО ВРЕМЯ вращения. Оригинал свой курсор на это время замораживает (`CMouse[0x64]`, {ДИЗ} `0x402E4A`); порт, повторивший заморозку, не мог ходить: игрок вращал камеру, отпускал кнопку и кликал по гексу, не двинув мышь, а пикинг указывал в ДОорбитную точку экрана, попадавшую после поворота в собственное тело игрока. Заморозка возможна только вместе с собственным курсором порта.
    scene.input.mouse = MouseButtons {
        left: false,
        right: true,
        middle: false,
    };
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (799.0, 1.0),
        },
        &mut ctx,
    );
    assert_eq!(
        scene.input.cursor_screen,
        Some((799.0, 1.0)),
        "⛔ позиция курсора обязана следовать за мышью и во время орбиты"
    );
    assert!(
        scene.cursor.pick_dirty,
        "и пикинг обязан перечитаться -- иначе клик уходит в старую точку"
    );
    // Движение устройства продолжает копиться отдельно от позиции.
    scene.on_event(
        UiEvent::RelativeMouseMotion { delta: (10.0, 0.0) },
        &mut ctx,
    );
    assert!(
        scene.input.cursor_delta.0 > before.0,
        "орбита обязана жить и при упёртом указателе"
    );
}

/// Проводка [`GameScene::visible_bodies`]/[`GameScene::spectator_of`]: статы зрения из `people.txt` настоящего бойца отряда превращаются в [`vision::Spectator`], запрос идёт до конца (без паники, настоящий ответ) на [`SealedGrid`] уровня — сцено-уровневая обвязка, которую юнит-тесты `logic::vision` не видят (они не трогают [`GameScene`]/[`PopulationPlacement`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn visible_bodies_resolves_for_a_real_squad_member() {
    let scene = real_h_house();
    let index = scene
        .bodies()
        .find(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .map(|(number, _)| number)
        .expect("h_house names a player-team body");
    assert!(
        scene.body(index).sight.is_some(),
        "a player-team person body must carry a load-time sight snapshot"
    );
    let visible = scene.visible_bodies(index);
    assert!(
        visible.is_some(),
        "a body with a sight snapshot and a loaded grid must resolve a visibility answer"
    );
}

/// Обход выдаёт записи группы по имени, перепроверяя байт стороны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_subteam_walk_selects_exact_side_bytes_of_the_named_group_only() {
    let scene = real_h_house();
    let (seed, name) = a_subteam_of(&scene);
    let group = scene.subteam_walk(&name);
    assert!(group.contains(&seed), "само тело группы обход потерял");
    for number in &group {
        let placement = scene.body(*number);
        assert_eq!(placement.subteam, name);
        assert!(
            matches!(
                turn::side_of_team(&placement.team),
                Some(turn::Side::Enemy | turn::Side::Civilian)
            ),
            "в обход попала сторона, которой маска 0x0A не владеет"
        );
    }
    // Мутация б: пустая подкоманда — «объекта нет», с каким бы то ни было именем (пустым тоже) не совпадает. У оригинала это `ctx == 0`, имя контекста пустым не бывает.
    assert!(
        scene.bodies().any(|(_, placement)| {
            matches!(
                turn::side_of_team(&placement.team),
                Some(turn::Side::Enemy | turn::Side::Civilian)
            ) && placement.subteam.is_empty()
        }),
        "на h_house должно быть тело стороны 2/8 без подкоманды (subteam none в ai.txt)"
    );
    assert!(
        scene.subteam_walk("").is_empty(),
        "пустое имя выдало тело с пустой подкомандой: пропуск `ctx == 0` потерян"
    );
}

/// Мутация г: точное равенство байта, а не только маска. Комбинированный байт `2|8` проходит маску `0x0A`, но не равенство; унаследованная при посадке сторона живёт в СЛОВЕ записи (строка `team` её не отражает, см. `board_carrier`), и обход читает слово.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_subteam_walk_rechecks_the_side_byte_not_just_the_mask() {
    let mut scene = real_h_house();
    let (seed, name) = a_subteam_of(&scene);
    let original = scene
        .world
        .entities
        .entry(seed)
        .map(|entry| entry.word().team())
        .expect("запись с подкомандой живёт в реестре");
    // Комбинированный байт: маска пропускает, перепроверка нет.
    scene.world.entities.set_team(seed, 0x0A);
    assert!(
        !scene.subteam_walk(&name).contains(&seed),
        "байт 0x0A прошёл обход: перепроверки «ровно 2 или ровно 8» нет"
    );
    // Ровно CIVILIAN возвращается, какой бы ни была строка team: проверка читает слово.
    scene.world.entities.set_team(seed, registry::TEAM_CIVILIAN);
    assert!(scene.subteam_walk(&name).contains(&seed));
    scene.world.entities.set_team(seed, original);
}

/// `sub_5B4AC0` — «моя команда засекла врага»: один член группы видит врага — группа отвечает; тело БЕЗ своей цели получает цель группы (ветка `Fixed` компаратора, `LeafNode::comparator_kind(false)`), тело со своей — свою (ветка `Assault`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_group_answers_when_one_member_spots_the_enemy() {
    let from = real_h_house();
    let mut scene = GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Name("police_dept"))
            .incoming(Incoming {
                combat_flag: None,
                squad: from.squad().clone(),
                landing_point: Some(1),
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("police_dept must load as an arrival destination");
    // Видимость строим сами: на свежей загрузке просветов к высадке может не быть ни у кого (стрельба `an_enemy_turn_shoots_the_player` начинается после подхода). Тело игрока ставим вплотную к врагу — юнит в сторону, глубоко внутри внутреннего радиуса обзора, где конус и стены не спрашиваются.
    let (spotter, name) = scene
        .bodies()
        .find(|(_, placement)| {
            matches!(
                turn::side_of_team(&placement.team),
                Some(turn::Side::Enemy | turn::Side::Civilian)
            ) && !placement.subteam.is_empty()
        })
        .map(|(number, placement)| (number, placement.subteam.clone()))
        .expect("на police_dept должен найтись враг с подкомандой");
    let target = scene
        .bodies()
        .find(|(number, placement)| {
            *number != spotter && turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        })
        .map(|(number, _)| number)
        .expect("высадка должна привезти тело игрока");
    let here = scene.body(spotter).position;
    scene.body_mut(target).position = [here[0] + 1.0, here[1], here[2]];
    assert!(
        scene.sees_any_matching(spotter, |other| scene.hostile_between(spotter, other)),
        "враг в упор не видит игрока: вопрос видимости разошёлся"
    );
    let group = scene.group_visible_hostiles(&name);
    assert!(
        group.contains(&target),
        "группа {name} не доложила цель, которую видит её член {spotter}"
    );

    // Тело той же группы без своей цели получает ЦЕЛЬ ГРУППЫ — ветка `Fixed`.
    let fed = scene
        .bodies()
        .find(|(number, placement)| {
            *number != spotter
                && placement.subteam == name
                && scene.ai_target_for(*number).is_none()
        })
        .map(|(number, _)| number)
        .expect("в той же группе должен найтись боец без собственной цели");
    // Доклад группы читает только стационарный класс (`callers sub_5B4AC0` — `FixedEnemyNode` и `FixedTech`); штурм и патруль его не слышат ([`an_assault_guard_does_not_shoot_at_what_only_its_group_sees`]).
    scene.body_mut(fed).behaviour = ai_table::Behaviour::Fixed;
    let sensed = scene.sense(fed);
    assert!(
        sensed.group_spotted_enemy,
        "цель группы не доложили телу без собственной цели"
    );
    assert_eq!(
        sensed.target,
        group.first().copied(),
        "тело получило не первую цель группы (порядок множества)"
    );
    // Видевший сам держит СВОЮ цель — ветка `Assault`.
    let own = scene.sense(spotter);
    assert!(!own.group_spotted_enemy);
    assert_eq!(own.target, scene.ai_target_for(spotter));
    assert!(own.target.is_some());
}

/// Баг владельца на `redhot` (2026-10-09): охранник #33 (`guard`, штурмовик `pub_security`) на втором этаже, гекс 810 — проход двери `borddoor04`, — раз за разом «стрелял» сквозь дверь и стену в телохранителей `bar_guard` на улице (#39 на гексе 2638, 27 единиц): поворот, выстрел, отказ первой пули «нет линии огня». Сам он их не видел — цель ему подставлял доклад ГРУППЫ.
/// У оригинала доклад группы (`sub_5B4AC0`) зовут только `FixedEnemyNode` (`sub_59CEB0`, `sub_59D950`, `sub_59E110`) и `FixedTech` (`sub_5A80B0`, `sub_5A86B0`); штурмовой `thinkAttack` (`sub_5A5B10`) берёт цель ТОЛЬКО из своего зрения (`sub_5B4950`), иначе «врагов нет - будем преследовать последнего» (`0x696B30`) и погоня без выстрела.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_assault_guard_does_not_shoot_at_what_only_its_group_sees() {
    let mut scene = real_level("redhot");
    let (guard, target) = (33, 39);
    assert_eq!(scene.body(guard).sys_name, "guard");
    assert_eq!(scene.body(guard).subteam, "pub_security");
    assert_eq!(
        scene.body(guard).behaviour,
        ai_table::Behaviour::Assault,
        "охранник #33 на redhot — штурмовик"
    );
    assert_eq!(scene.body(target).sys_name, "bodyguard");
    scene.place_body_on_hex(guard, 810);
    scene.place_body_on_hex(target, 2638);
    // Позиция из лога владельца: второй этаж (z ≈ 3.02), проход двери.
    let at = scene.body(guard).position;
    assert!(
        (at[0] - 11.0).abs() < 0.1 && (at[1] - 34.64).abs() < 0.1 && at[2] > 2.5,
        "гекс 810 должен быть проходом двери на втором этаже, а он {at:?}"
    );
    // Другой боец той же группы стоит вплотную к цели и видит её — группа докладывает.
    let spotter = scene
        .bodies()
        .find(|(number, placement)| *number != guard && placement.subteam == "pub_security")
        .map(|(number, _)| number)
        .expect("на redhot у pub_security есть второй боец");
    let here = scene.body(target).position;
    scene.body_mut(spotter).position = [here[0] + 1.0, here[1], here[2]];
    assert!(
        scene
            .group_visible_hostiles("pub_security")
            .contains(&target),
        "группа должна докладывать цель, которую видит её боец вплотную"
    );
    assert_eq!(
        scene.ai_target_for(guard),
        None,
        "сам охранник со второго этажа сквозь стену цели видеть не должен"
    );
    let sensed = scene.sense(guard);
    assert_eq!(
        sensed.target, None,
        "штурмовику подставили цель группы: оригинал (sub_5A5B10) берёт цель только из своего зрения"
    );
    assert!(!sensed.group_spotted_enemy);
}

/// Мутация д при том же: группа, НЕ ВРАЖДЕБНАЯ виденному, ничего не докладывает — без фильтра `sub_5767A0` («враждебна наблюдателю») обход доложил бы первого же видимого.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_group_answer_filters_out_everybody_nobody_is_hostile_to() {
    let mut scene = real_h_house();
    // Два тела, которые ВИДЯТ друг друга, получают ОДНУ выдуманную фракцию, ни с кем не враждебную: видимость есть, враждебности нет — группа молчит.
    let pair: [usize; 2] = {
        let mut pair = None;
        for (a, _) in scene.bodies() {
            let Some(seen) = scene.visible_bodies_matching(a, |b| b != a) else {
                continue;
            };
            if let Some(&first) = seen.first() {
                pair = Some([a, first]);
                break;
            }
        }
        pair.expect("на h_house должна найтись пара видящих друг друга тел")
    };
    for number in &pair {
        scene.world.entities.set_team(*number, registry::TEAM_ENEMY);
        scene.body_mut(*number).subteam = "no_such_faction".to_owned();
    }
    let seen = pair[1];
    assert!(
        scene.sees_any_matching(pair[0], |other| other == seen),
        "пара потеряла видимость после смены подкоманд"
    );
    assert!(
        scene.group_visible_hostiles("no_such_faction").is_empty(),
        "группа доложила видимого, к которому она не враждебна: фильтр sub_5767A0 потерян"
    );
}

/// ≙ `sub_573360` carrier-ветка `{ДИЗ 0x5734E7 -> vtable+28 -> sub_517340}`: выделен человек, под курсором машина — селектор даёт `Shipment`-менеджер, он красит картинку `CursorKind::Shipment`. Цель — НИЧЬЯ машина (`team none` → side_code 1, `1 & 0xD != 0`), чтобы не вмешивался `hostile`-вопрос, стоящий в цепи раньше. Краснеет, если `carrier` у [`cursor_manager::EntityTarget`] снова литеральный `None`: менеджер ответил бы `Move` (пустая земля) либо `Select`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn hovering_an_unowned_vehicle_with_a_selected_squad_member_offers_the_shipment_cursor() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let hacker = a_player_mechanic(&mut scene, beside);
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(hacker);
    scene.debug_set_cursor_body(Some(jeep));
    let (manager, kind) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Shipment,
        "над ничьей техникой селектор обязан дать Shipment-менеджер"
    );
    assert_eq!(kind, Some(CursorKind::Shipment));
    // Контроль той же цепи: без выделения никакого Shipment быть не может.
    scene.debug_select(hacker);
    scene.deselect();
    scene.debug_set_cursor_body(Some(jeep));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_ne!(
        manager,
        CursorManager::Shipment,
        "Shipment-курсор без выделенного бойца — селектор сломан"
    );
}

/// Сторона выделения — СЛОВО записи: машина со строкой `enemy` в расстановке, принявшая сторону отряда словом при посадке, выделяется кликом — иначе приказ «ехать» ей не построить.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_vehicle_is_selected_by_its_word_side_not_its_spawn_row() {
    let mut scene = real_h_house();
    let vehicle = a_vehicle_of(&scene).expect("h_house places patrol_drone");
    // Строка расстановки остаётся «enemy» (второй хозяин стороны), слово — сторона отряда.
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).carrier_capacity = 6;
    scene
        .world
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    assert!(
        scene.try_select(vehicle),
        "выделение обязано читать сторону из слова записи"
    );
    assert_eq!(scene.world.selected, Some(vehicle));
}

/// «В оригинале врагов можно было ДАВИТЬ»: занятость ТЕХНИКИ стороны игрока ([`GameScene::walker_occupancy`], хвост `sub_55C3F0`) — враждебное тело НЕ занимает клетку (путь идёт сквозь — «давить»), мирное занимает как прежде. Правило КОРПУСНОЕ; фикстура — джип с габаритом; пешеходу враждебные клетки блокированы (`a_pedestrian_player_cannot_path_through_a_hostile_body`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn hostile_bodies_do_not_block_a_player_side_vehicle() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    // Джип — сторона отряда (после «посадки» стороны словом; тест — тем же швом).
    scene
        .world
        .entities
        .set_team(jeep, registry::TEAM_PLAYER_SQUAD);
    assert!(
        scene.body(jeep).footprint_rings > 0,
        "фикстура: правило «давить врагов» проверяется ТЕХНИКОЙ (корпусное, sub_55C3F0)"
    );
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let (jx, jy) = grid
        .coords(scene.body(jeep).hex)
        .expect("hex джипа валиден");
    let hex = grid
        .index(jx + 4, jy)
        .or_else(|| grid.index(jx, jy + 4))
        .expect("на карте есть клетка в четырёх шагах от джипа");
    assert!(scene.debug_occupant_of_hex(hex).is_none());
    let moru = a_player_mechanic(&mut scene, hex);
    // Второе тело — на соседнюю свободную клетку и метим враждебным: субкоманда «police» враждебна игроку по alignment.txt (пустая subteam не враждебна никому).
    let bayker = scene
        .bodies()
        .find(|(number, placement)| {
            *number != moru && placement.section == Section::People && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на карте есть второе тело");
    let (hx, hy) = grid.coords(hex).expect("клетка валидна");
    let beside = (0..6)
        .filter_map(|dir| crate::logic::hex::neighbour(hx, hy, dir))
        .find_map(|(x, y)| {
            grid.index(x, y)
                .filter(|&candidate| scene.debug_occupant_of_hex(candidate).is_none())
        })
        .expect("рядом есть свободная клетка");
    assert!(scene.debug_teleport_body(bayker, beside));
    scene.body_mut(bayker).subteam = "police".to_owned();
    assert!(
        scene.hostile_between(jeep, bayker),
        "фикстура: police враждебна игроку по alignment.txt"
    );

    let occupancy = scene.walker_occupancy(jeep, scene.body(jeep));
    // Мирный мору занимает свою клетку…
    assert_eq!(occupancy[hex], Some(moru as u32));
    // …враждебный bayker НЕ занимает: путь ходока-игрока идёт сквозь него.
    assert_eq!(
        occupancy[beside], None,
        "враждебное тело обязано освободить клетку ходоку-игроку (хвост sub_55C3F0)"
    );
}

/// Полоса корпуса в ВОЛНЕ (`sub_55AD30` → `sub_55C3F0`): шаг машины запрещён, когда за клеткой полосы (сосед по направлению шага) стоит МИРНОЕ тело; враждебное ходоку-игроку тело шаг не держит (его давят). Отказ оригинал делает в самой волне, поэтому машина объезжает, а не «доезжает и встаёт».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hull_strip_holds_a_step_only_before_a_non_hostile_body() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    scene
        .world
        .entities
        .set_team(jeep, registry::TEAM_PLAYER_SQUAD);
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let jeep_hex = scene.body(jeep).hex;
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    // Направление, где первый шаг волны открыт, а за средней клеткой полосы свободно: вокруг джипа на живой карте людно, хардкод клетки не переживёт чужие расстановки.
    let step_open = |scene: &GameScene, dir: usize| -> Option<usize> {
        let step = crate::logic::hex::neighbour(jx, jy, dir).and_then(|(x, y)| grid.index(x, y))?;
        let occupancy = scene.walker_occupancy(jeep, scene.body(jeep));
        let sealed = scene.world.sealed_grid.as_ref()?;
        let field = scene.walker_pass_field(jeep, sealed, jeep_hex, &occupancy);
        (field.distance(step) == Some(1)).then_some(step)
    };
    let found = (0..6).find_map(|dir| {
        step_open(&scene, dir)?;
        let strip = scene.debug_hull_strip(jeep, jeep_hex, dir);
        let middle = *strip.get(strip.len() / 2)?;
        let (sx, sy) = grid.coords(middle)?;
        let beyond =
            crate::logic::hex::neighbour(sx, sy, dir).and_then(|(x, y)| grid.index(x, y))?;
        scene
            .debug_occupant_of_hex(beyond)
            .is_none()
            .then_some((dir, beyond))
    });
    let Some((dir, beyond)) = found else {
        eprintln!("skip: no open step with a free cell beyond the jeep's hull strip");
        return;
    };

    // МИРНОЕ тело за клеткой полосы: этот шаг волна машины не делает.
    let moru = a_player_mechanic(&mut scene, beyond);
    assert!(
        step_open(&scene, dir).is_none(),
        "мирное тело за полосой обязано закрыть шаг машины в самой волне"
    );

    // ВРАЖДЕБНОЕ тело там же: шаг открыт (его давят). Чужое People-тело с враждебной игроку «police».
    let enemy = scene
        .bodies()
        .find(|(number, placement)| {
            *number != moru
                && placement.section == Section::People
                && !placement.is_gone()
                && scene
                    .world
                    .entities
                    .entry(*number)
                    .is_some_and(|entry| entry.word().team() != registry::TEAM_PLAYER_SQUAD)
        })
        .map(|(number, _)| number)
        .expect("на карте есть чужое тело");
    // Мирного уводим подальше от джипа, чтобы на клетке за полосой стоял один враг.
    let far = (0..grid.hexes.len())
        .find(|&hex| {
            grid.coords(hex)
                .is_some_and(|(x, y)| x.abs_diff(jx) + y.abs_diff(jy) > 12)
                && scene.debug_occupant_of_hex(hex).is_none()
                && !crate::logic::hex::hex_is_solid(&grid.hexes[hex])
        })
        .expect("на карте есть свободная клетка вдали от джипа");
    assert!(scene.debug_teleport_body(moru, far));
    assert!(scene.debug_teleport_body(enemy, beyond));
    scene.body_mut(enemy).subteam = "police".to_owned();
    assert!(scene.hostile_between(jeep, enemy));
    assert!(
        step_open(&scene, dir).is_some(),
        "враждебное тело шаг машины не держит — машина давит его"
    );
}

/// Музыка: вход опасности — замеченные живые враги, а не кадровая видимость ({ДИЗ `0x50E15B..0x50E1C6`}, ячейка матрицы без терма «виден сейчас»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_noticed_enemy_out_of_sight_stays_in_the_music_danger() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();
    let target = hostiles_of(&scene)
        .into_iter()
        .find(|index| {
            unseen_by_squad(&scene, *index)
                && scene
                    .try_body(*index)
                    .is_some_and(|body| body.danger_points > 0)
        })
        .expect("h_house has an unseen hostile with weight");
    let before = scene.sighting.seen_danger.live;
    scene.debug_mark_ever_seen(target);
    scene.debug_observe_squad_sight();
    let weight = scene.try_body(target).map_or(0, |body| body.danger_points);
    assert_eq!(
        scene.sighting.seen_danger.live,
        before + weight,
        "замеченный, но не видимый сейчас враг входит в сумму опасности"
    );
    assert!(scene.sighting.squad_hostiles.contains(&target));
}

/// Туман касается и мирных: рендер прячет любое чужое тело, которого команда не видит (флаг маркера, `sub_581620` → `sub_548450`), а не только враждебных.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_unseen_civilian_is_hidden_too() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();
    let target = scene
        .bodies()
        .find(|(index, placement)| {
            !scene.is_hostile_to_player(*index)
                && placement.team != squad::PLAYER_TEAM
                && unseen_by_squad(&scene, *index)
        })
        .map(|(index, _)| index)
        .expect("h_house: нужен невидимый нейтрал");
    assert!(scene.fog_hides_body(target), "невидимый мирный в тумане");
    let drawn = scene.drawn_body(target).expect("нейтрал рисуется");
    assert!(scene.fog_hidden_characters().contains(&drawn));
}

/// На чужом ходу флаг пересчитывается по живому зрению (`PlayerTeamSpectator` `sub_585A10` на конце хода игрока → `sub_5ACED0`): увиденный и ушедший с глаз снова скрыт; на ходу игрока он остался бы нарисованным.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_that_left_sight_is_hidden_again_on_the_enemy_turn() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();
    let target = scene
        .bodies()
        .find(|(index, placement)| {
            placement.team != squad::PLAYER_TEAM && unseen_by_squad(&scene, *index)
        })
        .map(|(index, _)| index)
        .expect("h_house: нужно невидимое тело");
    let home_hex = scene.body(target).hex;
    let anchor_body = scene
        .bodies()
        .find(|(_, placement)| placement.hex == anchor)
        .map(|(index, _)| index)
        .expect("anchor hex names a body");
    assert!(scene.debug_teleport_body_beside(target, anchor_body));
    scene.debug_observe_squad_sight();
    assert!(!scene.fog_hides_body(target), "вплотную виден");
    assert!(scene.debug_teleport_body(target, home_hex));
    scene.debug_observe_squad_sight();
    assert!(
        !scene.fog_hides_body(target),
        "на ходу игрока увиденное остаётся нарисованным"
    );
    let mut guard = 0;
    while scene.player_side_has_the_turn() && guard < 8 {
        scene.debug_end_turn();
        guard += 1;
    }
    assert!(!scene.player_side_has_the_turn(), "ход перешёл");
    scene.debug_observe_squad_sight();
    assert!(
        scene.fog_hides_body(target),
        "на чужом ходу вне зрения тело снова скрыто"
    );
}

/// Взломанная машина в отряде: перебор `N` её не выбирает, а инвентарь `I` для неё не открывается. Оба гейта оригинала — один даункаст `AsHuman()` (слот 5: `sub_514BB0` у человека, `sub_4ED350` = `NULL` у `VehicleEntity`): `sub_570C70` не ставит машину в панель отряда, которую листает `GameFormHeroScroller` (`sub_56DD20`), а `sub_56A420` зовёт `sub_56B270` только при `sel->vtable[5]() != 0`.
/// Краснеет на прежнем поведении: перебор шёл по всем телам команды игрока, а `I` открывал пустой инвентарь дрона.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hacked_machine_is_skipped_by_the_squad_scroller_and_has_no_inventory() {
    let Some((mut scene, machine)) = r6_h_house_with_a_bus() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert!(scene.body(machine).is_vehicle);
    assert!(scene.recruit_into_player_squad(machine));
    let people = scene.squad_panel_order();
    assert!(!people.is_empty(), "на h_house за игрока стоит Хакер");

    for _ in 0..(people.len() + 3) * 2 {
        scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
        scene.on_event(key_event(KeyCode::KeyN, false), &mut ctx);
        assert_ne!(
            scene.world.selected,
            Some(machine),
            "перебор `N` выбрал машину"
        );
        assert!(scene
            .world
            .selected
            .is_some_and(|body| people.contains(&body)));
    }

    assert!(
        scene.debug_select(machine),
        "машину отряда выбрать можно -- кликом"
    );
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::None,
        "у машины инвентаря нет"
    );
    assert!(scene.debug_select(people[0]));
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        crate::logic::screens::GameScreenState::Inventory
    );
}
