//! Тесты сцены: выбор, видимость, враждебность, занятость клеток.

use super::*;

/// ⛔ **Живой дефект 2026-08-16, баг 1: цифра увела с карты вместо выделения бойца.**
///
/// `1`…`0` — выделение бойца и НИЧЕГО больше, как в оригинале: `sub_569D80` читает
/// `byte_70DB8A` … `byte_70DB93`, то есть `DIK_1` … `DIK_0`, и уводом с карты не занимается.
/// Собственный приём порта `Shift`+цифра (уход через `exit_N`) удалён: игрок нажал `1` на
/// `china_town` и попал в «Свободную зону» — `china_town`'s `exit_1` (измерено по шипнутому
/// `Scripts/levels.txt`).
///
/// Обе стороны границы: с `Shift`ом и без него результат ОДИН И ТОТ ЖЕ, и это `Redraw` плюс
/// выделение, а не `Switch`.
#[test]
fn the_number_row_only_selects_squad_members_with_or_without_shift() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    assert_eq!(scene.level_name, "h_house");
    assert!(
        scene.selected().is_some(),
        "a bare `1` selects squad slot 1"
    );

    // ...и с зажатым `Shift`ом ровно то же самое. До правки эта ветка возвращала
    // `Switch(Gpu)` -- уход на `h_house`'s `exit_1` = `china_town`.
    scene.on_event(key_event(KeyCode::ShiftLeft, true), &mut ctx);
    assert!(scene.pressed.shift, "the modifier really is latched");
    let shifted = scene.on_event(key_event(KeyCode::Digit1, true), &mut ctx);
    assert!(
        matches!(shifted, SceneCmd::Redraw),
        "`Shift`+`1` must select too -- this port's own `exit_N` shortcut is gone"
    );
    assert_eq!(
        scene.level_name, "h_house",
        "`Shift`+`1` must not leave the level"
    );
}

/// 2026-09-23, живой баг «лифт уезжает сам»: клик по платформе БЕЗ модификатора —
/// приказ идти (`Move`), юза нет. До правки пик платформы давал
/// `Named { walkable: false }` → менеджер `Use` → подход юза → лифт переключался сам
/// от приказа «зайти в лифт».
#[test]
fn a_plain_click_on_the_platform_orders_a_move_and_does_not_use_the_lift() {
    kdr44_reset();
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    // Тот же гекс с Alt — Use: юз по-прежнему доступен модификатором.
    scene.held_keys.alt = true;
    let (manager, kind) = scene.debug_cursor_over_pick(800, 600);
    assert_eq!(manager, CursorManager::Use, "Alt над платформой — Use");
    assert_eq!(kind, Some(crate::logic::cursors::CursorKind::CanUse));
    scene.held_keys.alt = false;
}

/// **Финальная приёмка фракций-движка (байты `sub_575330`, 2026-09).** Выстрел игрока
/// в бойца охраны Лора (рядовой подкоманды `syndicate`: label `s_a` → `ai.txt` →
/// `subteam syndicate`) объявляет врагом ВСЮ фракцию — без единого `alignment()` в
/// скриптах. Разбор скриншота владельца (оригинал, 22.09) закрыт байтами: лексер
/// оригинала (`sub_5FBDA0`) действительно держит `/* … */`, 35 обёрнутых файлов КДР
/// мертвы и в оригинале, `syndicate_under_attack` (`lower.act:86`) не существует ни для
/// одного движка — строку «Синдикат — Игрок — враги» на скриншоте писал НЕ скрипт, а
/// движковый писатель `sub_575330`, и его контракт переносится здесь.
///
/// Четыре наблюдаемых (после переснятия контракта 2026-09-23,
/// `docs/audit/recon-faction-relations-model.md`):
///
/// 1. **постоянная запись**: пара `syndicate`↔`player` стоит в ЖИВОЙ таблице и в журнале
///    оверрайдов кампании (переживёт уровни/сейвы) — имя↔имя ветка `sub_575330` пишет тем
///    же писателем, что акт `alignment()`; рантайм-контейнер `logic_enemy_detector` ПУСТ;
/// 2. **читатель**: оба направления отвечают Enemy — статикой, без контейнеров;
/// 3. **ЛЕНТА** содержит «Синдикат — Игрок — враги» (golden из шипнутых таблиц) — строка
///    от движкового писателя, как у оригинала;
/// 4. **вся подкоманда**: любой другой солдат той же подкоманды теперь враг player-стороне
///    ([`Self::is_hostile_to_player`] ≙ `sub_576130`), bar_guard'ы при своём.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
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

    // 1) ПОСТОЯННАЯ запись: оверрайд кампании + живая таблица; рантайм-контейнер ПУСТ —
    //    вражда имя↔имя живёт в статике, как у акта alignment().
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
    // 3) ЛЕНТА: строка от движкового писателя — приёмка владельца дословно.
    let expected = crate::logic::str_res::format2(
        &kdr112_golden_word("lgc_enemies"),
        &kdr112_golden_name("syndicate"),
        &kdr112_golden_name("player"),
    );
    let feed = &scene.debug_messages()[before..];
    assert!(
        feed.iter().any(|line| *line == expected),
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
    // Повторное убийство той же фракции — гейт фактической смены: строки не добавляет.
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

/// **Проверка 3, первая половина. Тело, из глаз которого смотрит камера, курсор не
/// ловит.** ≙ предикат ④ `sub_546BC0` → `sub_445B70` при взведённом бите `0x20` маски `103`.
///
/// ⛔ **КРАСНЕЕТ на реализации без предиката** — то есть на той, что была до `R6`: порт знал
/// `sub_445B70` (он уже прячет это тело от рисования), но к трассировке его не применял.
///
/// Вход настоящий: кнопка «глаза» ([`GameScene::debug_toggle_person_camera`] ≙
/// `sub_56DEE0` case 4) на выделенном бойце, потом движение мыши событием.
#[test]
fn the_body_the_camera_looks_out_of_drops_out_of_the_cursor_ray() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

/// Ядро тумана: враждебное тело, которое отряд ни разу не видел, НЕ попадает в кадр —
/// [`GameScene::fog_hidden_characters`] отдаёт его РИСУЕМЫЙ индекс; своё тело не скрыто никогда.
#[test]
fn an_unseen_hostile_is_not_in_the_frame_but_a_squad_body_always_is() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    scene.debug_observe_squad_sight();

    // Материал для тумана обязан быть: хоть один враждебный, которого отряд сейчас не видит.
    // Все враги на виду — превращаем нейтрала во врага таблицей отношений (тот же
    // `EnemyDetector`, что читает `is_hostile_to_player`).
    let fog_target = hostiles_of(&scene)
        .into_iter()
        .find(|index| unseen_by_squad(&scene, *index))
        .map(|index| {
            assert!(
                scene.fog_hides_body(index),
                "невидимый враг обязан быть в тумане"
            );
            index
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
    // Память пуста ДО первого прохода зрения — на свежей сцене (не после observe выше)
    // проверять нечего: observe уже прошёл. Проверяем обратное направление ниже.
}

/// Память тумана: «увиденный однажды рисуется и дальше». Увидели (кадр зрения) — скрытие
/// снято; уведали за стену — НЕ вернулось. Та же память `ever_seen_hostiles`, что держит
/// значки KDR-94 («потеря видимости значок НЕ снимает»).
#[test]
fn a_hostile_seen_once_stays_drawn_after_it_leaves_sight() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // Подошёл вплотную — кадр зрения его увидел, скрытие снято.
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

    // Ушёл домой за стены — память держит, туман НЕ вернулся.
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

/// Shift+клик по земле — поворот выделенного НА МЕСТЕ к точке курсора.
///
/// Оригинал: клик `sub_5691D0` наполняет `EntityRotateManager`, машина состояний
/// `sub_56AE20` -> `sub_568800`: `sub_5ADFC0(сущность, atan2(dx,-dy), цена
/// `sub_527760`, 0x8187)` — бит 0 слова = списание МП. Курсор выбирается Shift'ом
/// и ничем иным (`sub_56DCB0`).
///
/// Тест идёт событийным путём: Shift через `on_event`, менеджер — кадровая цепочка
/// ([`Self::debug_cursor_over_pick`]), клик — `on_event` левой кнопки.
#[test]
fn a_shift_click_turns_the_selected_body_toward_the_point() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

    let (body, body_pos) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, placement)| (number, placement.position))
        .expect("на h_house стоит Хакер");
    scene.selected = Some(body);

    // Клетка в стороне от тела: центр гекса — мировая точка, как `device->hex`.
    let grid = scene.grid.as_ref().expect("h_house has a grid");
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
    let before = scene.active_rotation.is_some();
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    let Some(rotation) = scene.active_rotation.as_ref() else {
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

/// **`R4a2`: `disappear(X)` уносит тело ПО-НАСТОЯЩЕМУ** — на настоящей карте, глаголом,
/// а не правкой поля.
///
/// `[ПСК 0x51F590]` у движка удаление из реестра ЕСТЬ уничтожение объекта: слот обнуляется
/// (`[ДИЗ 0x51F5C2]`) и следом идёт удаляющий деструктор (`[ДИЗ 0x51F5CD: call [eax]]`);
/// отдельного «отцепить, но оставить жить» там нет
/// До `R4a2` порт тело помечал, и
/// пометка с реестром расходилась.
///
/// Гейты проверяются те же, что и до задачи — дефект, который порт повторяет чаще всего, это
/// «предикат верный, а один вызывающий его не спрашивает»: клетка освобождается, тело
/// перестаёт выбираться, уходит из списка своей стороны и перестаёт держать кольцо хода.
///
/// ⚠️ Смертью это НЕ является: [`GameScene::is_dead`] по прежнему номеру обязан отвечать
/// `false`, иначе `disappear` записал бы игроку убийства, которых не было
/// `R4a2b`: «не смерть»
/// проверяется здесь ТРЕМЯ следствиями, а не одним предикатом — ни трупа, ни выпавших вещей,
/// ни записи об убийстве. Пока тело лежало в хранилище помеченным, «трупа нет» держалось
/// строкой про поле `corpse`; тела больше нет вовсе, и держать это стало нечем, — а следствия
/// у трупа и вещей наблюдаемые: труп ОСТАЛСЯ БЫ нарисован (`sub_582180` переводит узел показа
/// в состояние 3, а не снимает его — `docs/audit/2026-08-23-registry-04-death.md` §2.2), а
/// вещи легли бы на землю, в общий склад ([`GameScene::debug_world_drops`], `sub_53DD60`).
#[test]
fn a_disappeared_body_is_really_gone_and_was_never_dead() {
    use crate::logic::pol::world::ScriptWorld;

    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // Сколько ФИГУР унесёт глагол: у оригинала `sub_5C6960` снимает узел со сцены
    // (`sub_5164E0` → `sub_546430`) вплотную перед удалением записи.
    let drawn_before = scene.prepared().characters.len();
    let drawn_doomed = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .filter_map(|(number, _)| scene.drawn_body(number))
        .count();
    assert!(drawn_doomed > 0, "жертва обязана рисоваться");
    // ...и обязана что-то нести, иначе проверка «вещей не осталось» мерила бы пустоту.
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

    // Настоящий глагол, а не правка поля: `PoL::DisappearAct` (`0x633460`) зовёт
    // `sub_5C6960` на КАЖДОЕ тело с этим именем.
    let taken = scene.disappear(&sys_name);
    assert!(taken >= 1, "глагол обязан унести хотя бы жертву");

    // ⛔ Фигуры сняты, и это же есть «трупа не осталось». Красных реализаций здесь две: та,
    // что снимает узел ПОСЛЕ удаления записи (рисуемый индекс лежит внутри записи, спросить
    // его будет уже не у кого), и та, что повела бы `disappear` дорогой смерти — там узел со
    // сцены НЕ снимают, а переводят в состояние 3, и фигура остаётся лежать трупом
    // (`[ДИЗ 0x5823B0..0x5823B7]`, `docs/audit/2026-08-23-registry-04-death.md` §2.2).
    assert_eq!(
        scene.prepared().characters.len(),
        drawn_before - drawn_doomed,
        "фигуры унесённых тел остались в кадре: либо узел снимается после удаления записи, \
             либо глагол пошёл дорогой смерти и оставил труп"
    );
    // ⛔ ...и вещей тоже не осталось. У смерти инвентарь перекладывается в общий склад вещей
    // на земле (`sub_53DD60`), а исчезновение не роняет ничего: тело уходит вместе со всем,
    // что несло. Красная реализация — та, что зовёт на этом пути `retire_dead_body`.
    assert_eq!(
        scene.debug_world_drops().len(),
        drops_before,
        "исчезновение уронило вещи на землю: это дорога смерти, а не исчезновения"
    );

    // ⛔ Тела нет вовсе — ни по номеру, ни в реестре. Реализация, которая тело только
    // помечает, здесь красная на первой же строке.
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

/// Review fix #4: [`GameScene::occupancy_by_hex`] must mark every non-trader placement's
/// OWN hex with its OWN entity number -- the exact `occupant` data
/// [`PassField::compute`]/[`PassField::border`] consume (task brief requirement 6).
#[test]
fn occupancy_by_hex_marks_each_non_trader_placement_at_its_own_hex() {
    let Some(scene) = real_h_house() else {
        return;
    };
    let grid_len = scene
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
    // Not a hard requirement (a level could ship none), but h_house is known to -- if this
    // ever stops holding the trader-exclusion half of this test silently stops exercising
    // anything.
    let _ = checked_a_trader;
}

/// M10: a vehicle blocks its whole footprint, not just the cell it stands on --
/// [`crate::logic::people::TechSize::occupied_rings`] rings of it (`sub_55B580`). `prison`
/// seats a `large` `armored_vechicle` (phase `0.1.2`) beside single-cell bodies, so this
/// exercises both the ringed and the single-cell case against real data.
///
/// It used to read `h_house`, whose two `large` `armored_vechicle`s sit on an EMPTY-phase row:
/// those belong to `spawnz(armored_vechicle)` in `first_scene_act` and a level load never seats
/// them (`load_population`'s own doc), so at phase 0 that map holds nothing but `tiny` drones.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn occupancy_by_hex_blocks_a_vehicles_whole_footprint() {
    let Some(scene) = real_level("prison") else {
        return;
    };
    let grid = scene.grid.as_ref().expect("prison ships a grid");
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

/// Review fix #4: `Tab` selects the first squad member from nothing, and a single-member
/// squad's cycle wraps straight back to itself (h_house's own squad is exactly one body,
/// `tests/logic_squad.rs`'s own corpus fact) -- [`multi_member_squads_key_n_cycle_wraps_after_the_last_one`]
/// below repeats this on a level with more than one member.
#[test]
fn key_n_selects_the_first_squad_member_and_a_single_member_squad_wraps_to_itself() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    // `PLAN.md` F1: the level already enters with the first squad member up, so `N` is
    // exercised from the state the game is really in. Cleared here on purpose, because what
    // this test is about is `N`'s own "nothing selected -> first slot" branch.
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

/// (G3), красная проба на настоящей сцене: busy — ПЕР-ТЕЛЬНЫЙ.
/// У тела walker играет активность (доворот — `RotateActivity` в ЕГО слоте `+0x10`),
/// тело other той же стороны слота не имеет: `sense(other).previous_action_busy`
/// обязан быть `false`. Прежний глобальный ответ (`activity_in_flight()`) морозил
/// узел other из-за активности walker — «одна идущая активность замораживает решения
/// всей стороны», чего у движка нет (`sub_5B8750` читает узел, а не мир).
#[test]
fn a_walking_body_freezes_only_its_own_node() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

/// Значок врага ставится по ТАБЛИЦЕ ОТНОШЕНИЙ, а не по колонке `team`.
///
/// ≙ `sub_56C300` → `sub_576130(entity) == 1`, то есть тот же `EnemyDetector`, что и у
/// боевого режима ([`GameScene::is_hostile_to_player`] ≙ `sub_576A80`).
///
/// ⛔ **Замер владельца 2026-08-29**: `Ctrl`+цифра возила камеру к Джобу и к другим НЕ врагам.
/// Причина в данных: в `Scripts/Spawn/china_town.txt` у `job` стоит `team="enemy"`, а строка
/// `player` в `Scripts/Logic/alignment.txt` перечисляет врагами только
/// `police mercenaries army s_service crusader` — ни `syndicate`, ни `trade_coalition`, ни
/// пустой фракции Джоба там нет.
///
/// Мутация: вернуть в `icon_frame` фильтр `side_of_team == Enemy` — проверка краснеет.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_enemy_icon_list_asks_the_alignment_table_not_the_team_column() {
    let Some(scene) = real_level("china_town") else {
        return;
    };
    // Данные игры: у Джоба `team="enemy"`, фракции нет вовсе.
    let job = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "job")
        .map(|(index, _)| index)
        .expect("china_town ships `job`");
    assert_eq!(
        turn::side_of_team(&scene.body(job).team),
        Some(turn::Side::Enemy),
        "именно поэтому прежний критерий его и брал"
    );
    assert!(
        !scene.is_hostile_to_player(job),
        "но врагом игрока Джоб не является -- значка над ним быть не должно"
    );
    // ...и то же самое для боевиков синдиката, которых прежний критерий тоже брал.
    let syndicate = scene
        .bodies()
        .find(|(_, placement)| placement.subteam == "syndicate")
        .map(|(index, _)| index)
        .expect("china_town ships syndicate bodies");
    assert!(
        !scene.is_hostile_to_player(syndicate),
        "`player` в alignment.txt перечисляет врагами police/mercenaries/army/s_service/\
             crusader -- синдиката там нет"
    );
    assert_eq!(
        scene.debug_alignment_relation(alignment::PLAYER_FACTION, "police"),
        alignment::Relation::Enemy,
        "а полиция -- враг, и вот её значки показывать надо"
    );
}

/// ≙ шаг 2 `sub_5B9540` (`0x5B963D..0x5B9714`): правило «сквозь кого МОЖНО
/// стрелять». Сторона стрелка `4` (отряд игрока) — тела на линии не проверяются ВООБЩЕ
/// (`[ДИЗ 0x5B9642 cmp eax,4; 0x5B9645 je]` — прыжок мимо луча); любой другой стрелок —
/// широкий луч `sub_51FFD0` по телам: никого не задел или задетый ВРАЖДЕБЕН стрелку
/// (`sub_5767A0`) — можно; задетый не враждебен — нельзя. Тела стоят высоко над землёй
/// (`z + 50`), чтобы мерить только правило, а не геометрию уровня.
#[test]
fn a_player_shot_passes_through_bodies_on_the_line() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let shooter = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    // Второго бойца отряда на h_house нет — «своим» становится гражданский (замена команды,
    // тот же приём, что `entities.set_team` в соседних тестах, но по строке `team`, которую
    // читает `hostile_between`).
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

/// Кольцо оранжевых огоньков под выделенным бойцом: владелец увидел его в оригинале, в порте
/// не было вовсе.
///
/// Числа тут не выдуманы — это `small_selection` из `3DEffects.txt`: два слоя,
/// `selection_1` (12 точек по 0.007) и `selection` (6 точек по 0.012), оба радиусом 0.5.
/// Тест ходит по НАСТОЯЩЕЙ таблице настоящего уровня, поэтому он же ловит и переименование
/// материала, и потерю строки из шипнутых данных.
#[test]
fn the_selected_body_wears_a_ring_of_lights_and_a_deselected_one_does_not() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // ⚠️ Уровень входится с УЖЕ выделенным первым бойцом (`select_on_level_entry` ≙
    // `sub_56EA70`), поэтому «пусто» проверяется явным снятием, а не на свежей сцене.
    scene.selected = None;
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

    // Кольцо стоит ВОКРУГ тела, радиусом 0.5 в плане, и приподнято на 0.5 над его точкой.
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
    scene.selected = None;
    assert!(scene.selection_ring_sprites().is_empty());
}

/// ⛔ **ГЕЙТ ИСТОЧНИКА ДЕЛЬТЫ.** Жалоба живого прогона: орбита правой кнопкой ощущается
/// медленнее оригинала и «с инерцией».
///
/// Причин было две, и ни одна не в формуле — та проверена соседним тестом и верна:
///
/// 1. **множителя чувствительности не было вовсе.** `system.input.sensitivity` жил в реестре и
///    не читался логикой ввода ни разу; в оригинале он сидит в устройстве
///    ([ДИЗ] `0x4AD1AA`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`), дефолт `1.7`
///    ([ДИЗ] `sub_4908A0`) ⇒ порт крутил ровно в `1.7` раза медленнее;
/// 2. **дельта бралась как разность двух позиций ОС-курсора** — величина, уже прошедшая кривую
///    ускорения указателя. Оригинал её не видит по построению: он читает относительные
///    счётчики DirectInput.
///
/// Полный гейт `--lib` прошёл эту правку зелёным до последнего теста — источник дельты не был
/// покрыт ничем, ровно как кнопка настроек часом раньше. Поэтому тест ходит СОБЫТИЯМИ.
#[test]
fn the_camera_takes_its_motion_from_the_device_scaled_by_the_sensitivity() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.mouse_sensitivity = 1.7;
    scene.cursor_delta = (0.0, 0.0);

    // Раз: сырое движение устройства копится, домноженное на чувствительность.
    scene.on_event(
        UiEvent::RelativeMouseMotion { delta: (10.0, 4.0) },
        &mut ctx,
    );
    assert!(
        (scene.cursor_delta.0 - 17.0).abs() < 1e-4 && (scene.cursor_delta.1 - 6.8).abs() < 1e-4,
        "10 счётчиков при чувствительности 1.7 обязаны дать 17, а не 10: {:?}",
        scene.cursor_delta
    );

    // Два: позиция ОС-курсора камеру НЕ двигает -- иначе движение зачлось бы дважды, и
    // вдобавок через кривую ускорения ОС.
    let before = scene.cursor_delta;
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
        scene.cursor_delta, before,
        "⛔ CursorPosition обязан двигать пикинг и краевой скролл, но не камеру"
    );

    // ⛔ Три: ПОЗИЦИЯ курсора обязана следовать за мышью и ВО ВРЕМЯ вращения. Оригинал свой
    // курсор на это время замораживает (`CMouse[0x64]`, [ДИЗ] `0x402E4A`), и порт это повторил —
    // после чего живой прогон 2026-08-15 не смог ходить вовсе: игрок вращал камеру, отпускал
    // кнопку и кликал по гексу, не двинув мышь, а пикинг всё ещё указывал в ДОорбитную точку
    // экрана, которая после поворота камеры попадала в собственное тело игрока. Заморозка
    // возможна только вместе с собственным курсором порта; до тех пор — расхождение.
    scene.held_mouse_buttons = (false, true, false);
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (799.0, 1.0),
        },
        &mut ctx,
    );
    assert_eq!(
        scene.cursor_screen,
        Some((799.0, 1.0)),
        "⛔ позиция курсора обязана следовать за мышью и во время орбиты"
    );
    assert!(
        scene.cursor_pick_dirty,
        "и пикинг обязан перечитаться -- иначе клик уходит в старую точку"
    );
    // ...и движение устройства при этом продолжает копиться отдельно от позиции.
    scene.on_event(
        UiEvent::RelativeMouseMotion { delta: (10.0, 0.0) },
        &mut ctx,
    );
    assert!(
        scene.cursor_delta.0 > before.0,
        "орбита обязана жить и при упёртом указателе"
    );
}

/// [`GameScene::visible_bodies`]/[`GameScene::spectator_of`] wiring: a real squad body's own
/// `people.txt` sight stats resolve into a real [`vision::Spectator`], and the query itself
/// runs end to end (no panic, a real answer) against the level's own [`SealedGrid`] -- the
/// scene-level plumbing `logic::vision`'s own unit tests cannot see at all (they never touch a
/// real [`GameScene`]/[`PopulationPlacement`]).
#[test]
fn visible_bodies_resolves_for_a_real_squad_member() {
    let Some(scene) = real_h_house() else {
        return;
    };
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

/// M11-fix, audit `docs/audit/m5-tactical.md` F2: [`GameScene::visible_targets`] traces at the
/// bodies' LIVE stance, on both ends of the ray.
///
/// The test does not assume that crouching changes any particular pair's answer -- it SEARCHES
/// the shipped levels for a pair whose answer `vision::body_visible` itself gives differs
/// between the standing and the crouching flag, and only then checks that the scene agrees with
/// the crouching one. That keeps the expectation coming from `logic::vision` (an independent
/// source that this file's change does not touch) rather than from the code under test, and it
/// makes the test impossible to satisfy vacuously: if no such pair exists anywhere in the list,
/// the test fails rather than passing quietly.
///
/// The stance is written directly into the placement rather than through
/// [`GameScene::set_stance`], on purpose: that setter has its own MP and scuba gates and
/// what is under test here is the visibility read, not the gate.
#[test]
fn visibility_is_traced_at_the_live_stance_of_both_bodies() {
    const LEVELS: [&str; 3] = ["h_house", "prison", "science"];
    let mut checked_target_side = false;
    let mut checked_observer_side = false;
    for level in LEVELS {
        let Some(mut scene) = real_level(level) else {
            return;
        };
        // Whose visibility does the TARGET's own crouch change, and whose the OBSERVER's?
        let (target_pair, observer_pair) = {
            let Some(grid) = scene.sealed_grid.as_ref() else {
                continue;
            };
            let trace = Some(&scene.world_trace);
            let mut target_pair = None;
            let mut observer_pair = None;
            for observer_index in scene.body_numbers() {
                let Some(spectator) = scene.spectator_of(observer_index) else {
                    continue;
                };
                let observer = scene.body(observer_index);
                let eye = |crouching: bool| {
                    [
                        observer.position[0],
                        observer.position[1],
                        vision::eye_height(observer.position[2], crouching),
                    ]
                };
                for (target_index, target) in scene.bodies() {
                    if target_index == observer_index {
                        continue;
                    }
                    let seen = |observer_crouching: bool, target_crouching: bool| {
                        vision::body_visible(
                            &spectator,
                            eye(observer_crouching),
                            target.position,
                            target_crouching,
                            grid,
                            observer.hex,
                            target.hex,
                            trace,
                        )
                    };
                    if target_pair.is_none() && seen(false, false) != seen(false, true) {
                        target_pair = Some((observer_index, target_index, seen(false, true)));
                    }
                    if observer_pair.is_none() && seen(false, false) != seen(true, false) {
                        observer_pair = Some((observer_index, target_index, seen(true, false)));
                    }
                }
            }
            (target_pair, observer_pair)
        };

        if let Some((observer_index, target_index, expected)) = target_pair {
            if !checked_target_side {
                scene.body_mut(target_index).stance = movepoints::Stance::Crouch;
                let visible = scene
                    .visible_bodies(observer_index)
                    .expect("the observer resolved a spectator during the search above");
                assert_eq!(
                    visible.contains(&target_index),
                    expected,
                    "{level}: body {target_index} crouched, so the scene must answer the way \
                         `vision::body_visible` answers for a crouching TARGET"
                );
                scene.body_mut(target_index).stance = movepoints::Stance::SimpleStand;
                checked_target_side = true;
            }
        }
        if let Some((observer_index, target_index, expected)) = observer_pair {
            if !checked_observer_side {
                scene.body_mut(observer_index).stance = movepoints::Stance::Crouch;
                let visible = scene
                    .visible_bodies(observer_index)
                    .expect("the observer resolved a spectator during the search above");
                assert_eq!(
                    visible.contains(&target_index),
                    expected,
                    "{level}: body {observer_index} crouched, so the scene must trace from \
                         the CROUCHED eye height"
                );
                checked_observer_side = true;
            }
        }
        if checked_target_side && checked_observer_side {
            break;
        }
    }
    assert!(
        checked_target_side,
        "no shipped pair in {LEVELS:?} changes visibility when the TARGET crouches -- the \
             test proved nothing and must not pass"
    );
    assert!(
        checked_observer_side,
        "no shipped pair in {LEVELS:?} changes visibility when the OBSERVER crouches -- the \
             test proved nothing and must not pass"
    );
}

/// KI-общий: обход выдаёт записи группы по имени, перепроверяя байт стороны.
#[test]
fn the_subteam_walk_selects_exact_side_bytes_of_the_named_group_only() {
    let Some(scene) = real_h_house() else {
        return;
    };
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
    // (мутация б): пустая подкоманда -- «объекта нет», она не совпадает НИ С КАКИМ именем,
    // включая пустое. У оригинала это `ctx == 0`, и имя контекста пустым не бывает.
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

/// (мутация г): точное равенство байта, а не только маска. Комбинированный байт `2|8`
/// проходит маску `0x0A`, но не равенство; унаследованная при посадке сторона живёт в СЛОВЕ
/// записи (строка `team` её не отражает, `board_carrier`'s own doc) -- и обход читает слово.
#[test]
fn the_subteam_walk_rechecks_the_side_byte_not_just_the_mask() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let (seed, name) = a_subteam_of(&scene);
    let original = scene
        .entities
        .entry(seed)
        .map(|entry| entry.word().team())
        .expect("запись с подкомандой живёт в реестре");
    // Комбинированный байт: маска пропускает, перепроверка -- нет.
    scene.entities.set_team(seed, 0x0A);
    assert!(
        !scene.subteam_walk(&name).contains(&seed),
        "байт 0x0A прошёл обход: перепроверки «ровно 2 или ровно 8» нет"
    );
    // Ровно CIVILIAN -- возвращается, ЧЕМ БЫ ни была строка team: проверка читает слово.
    scene.entities.set_team(seed, registry::TEAM_CIVILIAN);
    assert!(scene.subteam_walk(&name).contains(&seed));
    scene.entities.set_team(seed, original);
}

/// KI-2: `sub_5B4AC0` -- «моя команда засекла врага». Один член группы видит врага -- группа
/// отвечает; тело БЕЗ собственной цели получает цель группы (ветка `Fixed` компаратора,
/// `LeafNode::comparator_kind(false)`), тело со своей -- свою (ветка `Assault`).
#[test]
fn the_group_answers_when_one_member_spots_the_enemy() {
    let Some(from) = real_h_house() else {
        return;
    };
    let mut scene = GameScene::load_arriving(
        Rc::new(Assets::new(game_dir())),
        "police_dept",
        Incoming {
            squad: from.squad().clone(),
            landing_point: Some(1),
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("police_dept must load as an arrival destination");
    // Видимость строим сами: на свежей загрузке просветов к высадке может не быть ни у
    // кого (стрельба `an_enemy_turn_shoots_the_player` начинается после подхода). Ставим
    // тело игрока вплотную к врагу -- юнит в сторону, глубоко внутри внутреннего радиуса
    // обзора, где конус и стены не спрашиваются.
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

    // Тело той же группы без собственной цели получает ЦЕЛЬ ГРУППЫ -- и это ветка `Fixed`.
    let fed = scene
        .bodies()
        .find(|(number, placement)| {
            *number != spotter
                && placement.subteam == name
                && scene.ai_target_for(*number).is_none()
        })
        .map(|(number, _)| number)
        .expect("в той же группе должен найтись боец без собственной цели");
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
    // ...а видевший сам держит СВОЮ цель -- ветка `Assault`.
    let own = scene.sense(spotter);
    assert!(!own.group_spotted_enemy);
    assert_eq!(own.target, scene.ai_target_for(spotter));
    assert!(own.target.is_some());
}

/// (мутация д) при том же KI-2: группа, НЕ ВРАЖДЕБНАЯ виденному, ничего не докладывает --
/// без фильтра `sub_5767A0` («враждебна наблюдателю») обход доложил бы первого же видимого.
#[test]
fn the_group_answer_filters_out_everybody_nobody_is_hostile_to() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Два тела, которые ВИДЯТ друг друга, получают ОДНУ (выдуманную для проверки) фракцию,
    // ни с кем не враждебную: видимость есть, враждебности нет -- группа молчит.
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
        scene.entities.set_team(*number, registry::TEAM_ENEMY);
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

/// Аудит §7.3: фильтр «на кого
/// кидаться» (`sub_5B4CB0`, маска `256`) — это ВИД ЧЕЛОВЕК (`sub_516AC0(entity) & 256`), а не
/// враждебность. Видимый мирный человек — ДОПУСТИМАЯ цель (бот «реклама» ходит за прохожим),
/// прежний тест «мирный не манит бота» закреплял опровергнутое чтением бита и обновлён.
/// Видимая ТЕХНИКА (вид `0x200`) маску человека не проходит.
///
/// Прежняя половина теста «враждебное тело проходит» (`police` ↔ `player`) проверяла
/// `hostile_between`, которого в `sub_5B4CB0` нет вовсе — боевой фильтр с отношением живёт в
/// отдельном `sub_5B4950`. Зонная половина `sub_5B4E00` покрыта тестом
/// `a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands`.
#[test]
fn a_bot_chases_any_visible_human_and_never_a_vehicle() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let (bot, passerby) = bots_of(&scene)
        .into_iter()
        .find_map(|bot| {
            scene
                .visible_bodies(bot)
                .and_then(|seen| seen.into_iter().next().map(|other| (bot, other)))
        })
        .expect("нужна пара «бот — видимое тело»");

    // Видимый человек мирен (подкоманды ботов ни с кем не воюют) — и всё же кандидат.
    assert_eq!(
        scene.entities.entry(passerby).map(|e| e.word().kind()),
        Some(registry::KIND_PEOPLE),
        "подопытное тело в {CIVIL_LEVEL} обязано быть человеком"
    );
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        targets.contains(&passerby),
        "видимый мирный человек {passerby} — кандидат (вид, не враждебность): {targets:?}"
    );

    // Та же точка обзора, но прохожий переписан в вид «техника» (`sub_516AC0` отвечает
    // `0x200`) — маска `256` его больше не пропускает.
    scene
        .entities
        .clear_word_bits(passerby, registry::KIND_PEOPLE);
    scene
        .entities
        .set_word_bits(passerby, registry::KIND_VEHICLE);
    let targets = AiWorld::bot_visible_targets(&mut scene, bot, None);
    assert!(
        !targets.contains(&passerby),
        "видимая техника не проходит маску человека: {targets:?}"
    );
}

/// Шаг 1 ≙ `sub_573360` carrier-ветка `[ДИЗ 0x5734E7 -> vtable+28 -> sub_517340]`:
/// выделен человек, под курсором машина — селектор даёт `Shipment`-менеджер, и тот красит
/// картинку `CursorKind::Shipment`. Цель — НИЧЬЯ машина (`team none` → side_code 1,
/// `1 & 0xD != 0`), чтобы в тест не вмешивался `hostile`-вопрос, стоящий в цепи раньше.
///
/// ⛔ КРАСНЕЕТ на реализации, где `carrier` у [`cursor_manager::EntityTarget`] снова
/// литеральный `None`: менеджер ответил бы `Move` (пустая земля) либо `Select`.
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

/// (пункт 3, вторая половина): сторона выделения — СЛОВО записи. Машина со
/// строкой `enemy` в расстановке, принявшая сторону отряда словом при посадке, обязана
/// выделяться кликом — иначе приказ «ехать» ей не построить вовсе.
#[test]
fn a_vehicle_is_selected_by_its_word_side_not_its_spawn_row() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let vehicle = a_vehicle_of(&scene).expect("h_house places patrol_drone");
    // Строка расстановки остаётся «enemy» (второй хозяин стороны), слово — сторона отряда.
    scene.body_mut(vehicle).is_tech = true;
    scene.body_mut(vehicle).carrier_capacity = 6;
    scene
        .entities
        .set_team(vehicle, registry::TEAM_PLAYER_SQUAD);
    assert!(
        scene.try_select(vehicle),
        "выделение обязано читать сторону из слова записи"
    );
    assert_eq!(scene.selected, Some(vehicle));
}

/// (прогон 09.09 вечер-5: «в оригинале врагов можно было ДАВИТЬ»), волна
/// «игрок проходит сквозь NPC» (регрессия 81cacdbc): занятость ТЕХНИКИ стороны игрока
/// ([`GameScene::walker_occupancy`], хвост `sub_55C3F0`) — враждебное тело НЕ занимает
/// клетку (путь идёт сквозь — «давить»), мирное занимает как прежде. Правило КОРПУСНОЕ:
/// фикстура — джип с габаритом; пешеходу враждебные клетки блокированы
/// (`a_pedestrian_player_cannot_path_through_a_hostile_body`).
#[test]
fn hostile_bodies_do_not_block_a_player_side_vehicle() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    // Джип — сторона отряда (после «посадки» стороны словом; тест — тем же швом).
    scene.entities.set_team(jeep, registry::TEAM_PLAYER_SQUAD);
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
    // Второе тело — на соседнюю свободную клетку, и метим его враждебным: субкоманда
    // «police» враждебна игроку по alignment.txt (тест-ловушка пустой subteam не
    // враждебен никому).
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
    // …враждебный bayker — НЕ занимает: путь ходока-игрока идёт сквозь него.
    assert_eq!(
        occupancy[beside], None,
        "враждебное тело обязано освободить клетку ходоку-игроку (хвост sub_55C3F0)"
    );
}

/// «доехал и встал» (прогон вечер-5: «джип вообще не мог никуда поехать»):
/// полоса корпуса ([`GameScene::cut_path_at_swept_blockade`] ≙ `sub_55AD30`) режет путь на
/// первом переходе, чья полоса занята МИРНЫМ телом; враждебное тело полосу не блокирует
/// (его давят).
#[test]
fn the_hull_strip_cuts_the_route_only_before_a_non_hostile_body() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    scene.entities.set_team(jeep, registry::TEAM_PLAYER_SQUAD);
    let grid = scene.debug_grid().expect("china_town ships a grid").clone();
    let jeep_hex = scene.body(jeep).hex;
    // Ищем направление с СВОБОДНЫМ первым шагом и СВОБОДНОЙ клеткой полосы — на живой карте
    // вокруг джипа людно, хардкод клетки не переживает чужие расстановки.
    let (jx, jy) = grid.coords(jeep_hex).expect("hex джипа валиден");
    let found = (0..6).find_map(|dir| {
        let step1 =
            crate::logic::hex::neighbour(jx, jy, dir).and_then(|(x, y)| grid.index(x, y))?;
        if scene.debug_occupant_of_hex(step1).is_some() {
            return None;
        }
        let strip_cell = scene
            .debug_hull_strip(jeep, jeep_hex, dir)
            .into_iter()
            .find(|&hex| hex != step1 && scene.debug_occupant_of_hex(hex).is_none())?;
        let step2 = crate::logic::hex::neighbour(jx, jy, (dir + 1) % 6)
            .and_then(|(x, y)| grid.index(x, y))
            .filter(|&hex| scene.debug_occupant_of_hex(hex).is_none())?;
        Some((step1, step2, strip_cell))
    });
    let Some((step1, step2, strip_cell)) = found else {
        eprintln!("skip: no free strip cell around the jeep on this map seed");
        return;
    };
    let path = vec![step1, step2];

    // МИРНОЕ тело на клетке полосы первого перехода.
    let moru = a_player_mechanic(&mut scene, strip_cell);
    let cut = scene.cut_path_at_swept_blockade(jeep, path.clone());
    assert!(
        cut.len() < path.len(),
        "мирное тело в полосе обязано остановить машину до перехода"
    );

    // ВРАЖДЕБНОЕ тело там же — полоса чиста, путь цел (его давят): чужое People-тело
    // (НЕ переведённое в отряд — слово стороны остаётся 2/8 и ключ враждебности это
    // его субкоманда) с враждебной игроку «police».
    let enemy = scene
        .bodies()
        .find(|(number, placement)| {
            *number != moru
                && placement.section == Section::People
                && !placement.is_gone()
                && scene
                    .entities
                    .entry(*number)
                    .is_some_and(|entry| entry.word().team() != registry::TEAM_PLAYER_SQUAD)
        })
        .map(|(number, _)| number)
        .expect("на карте есть чужое тело");
    let moru_hex = scene.body(moru).hex;
    assert!(scene.debug_teleport_body(enemy, moru_hex));
    scene.body_mut(enemy).subteam = "police".to_owned();
    assert!(scene.hostile_between(jeep, enemy));
    let full = scene.cut_path_at_swept_blockade(jeep, path.clone());
    assert_eq!(
        full.len(),
        path.len(),
        "враждебное тело не блокирует полосу — машина давит его"
    );
}

/// Шаги 5–6 ≙ `VehicleMoveStrategy` (`sub_57F2C0`): у машины с водителем приказ Move
/// (слот 1 `sub_568480` → `Activity 0x8FBB`) ведёт её обычным `MoveActivity`; за каждый
/// шаг `UpdateMPDrv` списывает `speed = 4 − dexterity/25` (dex 40 → 3) из пула МАШИНЫ
/// (`VehicleContext+0x40`), а не водителя; «остаётся» выражается в шагах (`sub_581B00`:
/// `пул / speed`). Очки водителя при езде НЕ трогаются.
#[test]
fn a_driven_vehicle_walks_and_bills_its_own_speed_per_hex() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    // Водитель: moru, `mechanics 45` >= порога jeep `drive 35`.
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let driver = a_player_mechanic(&mut scene, beside);
    let mechanics = scene.body(driver).mechanics.expect("moru — человек");
    eprintln!("kdr test: водитель jeep — тело #{driver} (mechanics {mechanics})");
    scene.debug_board_carrier(jeep, driver);
    assert_eq!(scene.debug_driver_of(jeep), Some(driver), "за рулём не тот");
    scene.debug_set_current_mp(jeep, 54);
    // Выделить машину: `possess_any` обходит строку `team`, которая (известное расхождение
    // `N2`) после наследования слова остаётся `none`.
    scene.set_possess_any(true);
    assert!(scene.debug_select(jeep), "машина с водителем выделяется");

    // В бою: только там езда вообще платит (`sub_5C3800`).
    scene.debug_pin_combat_mode(Some(true));
    let start_hex = scene.body(jeep).hex;
    let mp_per_hex = scene
        .body(jeep)
        .movement
        .as_ref()
        .map(|movement| movement.mp_per_hex)
        .expect("у техники есть цена шага");
    assert_eq!(
        mp_per_hex, 3,
        "tech.txt: jeep dexterity 40 -> speed = 4 - 40/25 = 3, а не {mp_per_hex}"
    );
    // Цель — клетка в нескольких шагах: соседняя свободная клетка габарита.
    let target = a_free_cell_beside(&scene, jeep, 0);
    assert_ne!(start_hex, target, "машина не должна «ехать» на месте");
    // Маршрут, который построит сцена: то же поле (собственный габарит ходока не блокирует),
    // та же цель — длина нужна, чтобы сверить списание с числом шагов.
    let route_len = {
        let grid = scene.debug_sealed_grid().expect("china_town ships a grid");
        let mut occupancy: Vec<Option<u32>> = (0..grid.hexes.len())
            .map(|hex| scene.debug_occupant_of_hex(hex).map(|number| number as u32))
            .collect();
        for hex in GameScene::footprint_hexes(scene.debug_grid().expect("grid"), scene.body(jeep)) {
            if let Some(slot) = occupancy.get_mut(hex) {
                *slot = None;
            }
        }
        PassField::compute(grid, start_hex, occupant_lookup(&occupancy))
            .path_to(grid, target)
            .expect("цель машины достижима тем же полем")
            .len()
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_select(jeep);
    scene.debug_set_cursor_hex(Some(target));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(manager, CursorManager::Move, "приказ машине — обычный Move");
    scene.debug_tactical_click();

    // Гекс машины переписывается ОДИН раз — при прибытии (`sub_5BB8B0`'s mover). Ждём его.
    let mut frames = 0;
    while scene.body(jeep).hex == start_hex {
        tick_china_town(&mut scene, 4);
        frames += 4;
        assert!(frames < 2400, "машина не поехала от приказа Move");
    }
    assert_eq!(scene.body(jeep).hex, target, "машина доехала до цели");
    // Списание: ровно `speed × шагов` из пула МАШИНЫ (`VehicleContext+0x40`, UpdateMPDrv
    // visit-машина `sub_5BFA50`), а не из очков водителя.
    let mp_left = scene.body(jeep).current_mp.expect("пул машины жив");
    assert_eq!(
        54 - mp_left,
        mp_per_hex * route_len as i32,
        "списание не равно `speed × шагов`: путь {route_len} клеток, остаток {mp_left}"
    );
    // Пул водителя езда не трогает (у него свои очки — `статор+0x0C`).
    assert_eq!(
        scene.body(driver).current_mp,
        Some(45),
        "очки водителя изменила езда"
    );
}
