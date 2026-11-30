//! Акты кампании реально меняют уровень, на который смотрит игрок. **Ни один тест не зовёт метод
//! `ScriptWorld`, чтобы что-то произошло:** механизмы доказаны юнитами, но достигались ничем, и
//! юнит той же формы ничего нового не доказал бы. Каждый грузит РЕАЛЬНЫЙ уровень, гоняет РЕАЛЬНЫЕ
//! кадры [`GpuScene::tick`] (вызов оконного цикла) и смотрит, чем стал уровень. Кампании —
//! поставочные, где данные дают случай (вступительная сцена `h_house`); иначе ставится кампания
//! ровно с нужными объявлениями, но уровень, тела и кадры реальные. Без каталога игры тест тихо
//! пропускается, как остальные тесты крейта с шипнутыми данными.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use skin_ui::scene::{GpuScene, SceneCmd, UiElementState, UiEvent};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// A campaign of exactly the declarations one test needs — the shipped files are not loaded at all.
fn install_campaign(source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        "c4.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// Run `frames` REAL frames of the level: [`GpuScene::tick`], the same call the window loop makes.
/// Answers the LAST command the scene returned, so a test can see a level change happen.
fn run_frames(scene: &mut GameScene, frames: usize) -> SceneCmd {
    let mut last = SceneCmd::Continue;
    for _ in 0..frames {
        let mut ctx = kdgame::testkit::ctx();
        last = scene.tick(Duration::from_millis(50), &mut ctx);
    }
    last
}

/// НАЖАТИЕМ КЛАВИШИ, а не вызовом внутреннего метода: тест, зовущий внутреннюю функцию, покрывает
/// формулу, а не путь до неё.
/// `Y` и `N` — те же скан-коды, что читает `QuestionBox::on_event` (слот 37, `sub_477370`).
fn answer_recruit(scene: &mut GameScene, yes: bool) {
    let mut ctx = kdgame::testkit::ctx();
    scene.on_event(
        UiEvent::Key {
            code: if yes { KeyCode::KeyY } else { KeyCode::KeyN },
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
}

/// Крутить кадры, отвечая «да» каждому окну вербовки, которое успело подняться. Нужна потому, что
/// `add_hero` теперь ЖДЁТ игрока и держит очередь актов: без ответа очередь стоит вечно.
fn run_frames_answering(scene: &mut GameScene, frames: usize, yes: bool) {
    for _ in 0..frames {
        run_frames(scene, 1);
        if scene.debug_recruit_question().is_some() {
            answer_recruit(scene, yes);
        }
    }
}

/// How many bodies are IN the game right now — a corpse is not one.
///
/// Тела, которое `disappear(X)` унёс с карты, в обходе уже НЕТ вовсе — слот реестра освобождается
/// вместе с телом.
fn standing(scene: &GameScene) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone())
        .count()
}

/// ...and how many of them are the map's `team = enemy` rows — the column
/// `Scripts/Spawn/<level>.txt` spells, which is what the recon counts as «враждебных».
fn hostile(scene: &GameScene) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone() && placement.team == "enemy")
        .count()
}

// 1. the acceptance of the whole session: the opening scene of `h_house`

/// **Первая сцена игры реально меняет, кто стоит на карте.** `{ДАН}` `__sys.act:44` — `strigger
/// start_game = context(h_house,0) & hero(player) : … & first_scene_act.`, и `first_scene_act`
/// открывается:
///
/// ```text
/// disappear(controller) & disappear(controller_n) & disappear(controller_w)
///   & disappear(controller_w_n) & disappear(patrol_drone)
/// & spawnz(armored_vechicle) & spawnz(specops) & spawnz(specops_1)
///   & spawnz(specops_2) & spawnz(specops_3)
/// ```
///
/// Игрок видит 17 тел, 7 враждебных; сцена уносит ВСЕХ СЕМЕРЫХ (`disappear(controller)` снимает и
/// лёгкого, и среднего) и ставит ДВЕНАДЦАТЬ (`armored_vechicle` 2, `specops` **7** — его `sys_id`
/// называет две строки таблицы, `specops_1/2/3` по одному): 22 тела, 12 враждебных. Ни одного
/// скриптового глагола: уровень загружается, идут кадры, карта считается до и после — под тестом
/// вся цепочка (объявление уровня, `context`/`hero`, триггер, очередь актов,
/// `ScriptWorld::disappear`/`spawn_by_sys_id`, учёт населения).
#[test]
fn the_opening_scene_of_h_house_really_swaps_the_cast() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let (bodies_before, hostiles_before) = (standing(&scene), hostile(&scene));
    assert_eq!(
        (bodies_before, hostiles_before),
        (17, 7),
        "recon-script-09 §6.1: the player first sees 17 bodies, 7 of them hostile"
    );
    // Кого уносит сцена — по имени, не по счёту: ни одного из них на карте не осталось. ⛔ Все ПЯТЬ
    // имён (`patrol_drone` пропускался); счёт точный, не «больше нуля» (сцена уносит ВСЕХ СЕМЕРЫХ):
    // «больше нуля» прошло бы и на одном теле.
    let doomed = [
        "controller",
        "controller_n",
        "controller_w",
        "controller_w_n",
        "patrol_drone",
    ];
    let doomed_before = scene
        .bodies()
        .filter(|(_, placement)| doomed.contains(&placement.sys_name.as_str()))
        .count();
    assert_eq!(
        doomed_before, hostiles_before,
        "пять `disappear` обязаны накрывать ровно всех враждебных, которых видит игрок"
    );

    // The scene is a chain of acts, and the five `disappear`/five `spawnz` stand at its head; the
    // `say`/`run` verbs behind them are stubs that finish at once.
    run_frames(&mut scene, 60);

    assert_eq!(
        (standing(&scene), hostile(&scene)),
        (22, 12),
        "recon-script-09 §6.2: after `first_scene_act` 22 bodies stand, 12 of them hostile"
    );
    // «Индексы остальных не сдвигаются» проверяется прямо: тело адресуется номером слота реестра,
    // `disappear` слот освобождает, сдвиг соседей невозможен по устройству. Помеченных тел не
    // бывает — исчезновение снимает запись вместе с телом (`sub_5C6960` → `sub_51F590`, «удаление
    // из реестра ЕСТЬ уничтожение объекта»).
    let doomed_after = scene
        .bodies()
        .filter(|(_, placement)| doomed.contains(&placement.sys_name.as_str()))
        .count();
    assert_eq!(
        doomed_after, 0,
        "все пять `disappear` унесли своих: обход не имеет права выдать ни одного из них"
    );
}

/// Здесь, не в своём файле: нужна ровно эта сцена — `first_scene_act` делает пять `disappear` и
/// пять `spawnz`: освобождает семь номеров и раздаёт их двенадцати новым телам. `[ДИЗ
/// 0x516EB7..0x516ECC]` добавление отдаёт первый свободный слот с единицы, метки поколения нет; у
/// оригинала труп спутать с новым жильцом нельзя — он не в реестре сущностей, а в СКЛАДЕ СЦЕНЫ с
/// независимой нумерацией (`sub_401460`, «три независимых списка»). Дом трупа — СПИСОК, не таблица
/// по номеру: реализация «номер → труп» красная — новый жилец затёр бы труп или ответил бы вместо
/// него.
#[test]
fn a_corpse_outlives_the_reuse_of_the_number_it_had() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };

    // Тело, которое вступительная сцена снимет с карты, — значит его номер освободится и достанется
    // одному из двенадцати новых.
    let Some((number, sys_name)) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "controller")
        .map(|(number, placement)| (number, placement.sys_name.clone()))
    else {
        panic!("на h_house нет тела controller — таблица расстановки изменилась");
    };
    let position_before = scene.body(number).position;

    // Настоящая смерть: тот же `retire_dead_body`, которым кончают выстрел и взрыв.
    scene.debug_kill_body(number, None);
    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![number],
        "смерть положила труп в дом под номером {number}"
    );

    run_frames(&mut scene, 60);

    assert!(
        !scene
            .bodies()
            .any(|(_, placement)| placement.sys_name == sys_name),
        "исчезновение унесло всех {sys_name}: их записей в общем списке быть не должно"
    );
    let new_tenant = scene
        .try_body(number)
        .map(|placement| placement.sys_name.clone());
    assert!(
        new_tenant.is_some(),
        "освободившийся номер {number} обязан достаться кому-то новому — иначе тест ничего не \
         проверяет"
    );
    assert_ne!(
        new_tenant.as_deref(),
        Some(sys_name.as_str()),
        "по номеру {number} теперь стоит ДРУГОЕ тело"
    );

    // ...и труп при этом на месте, со своими собственными данными.
    let laid = scene.debug_corpse_display(number);
    assert_eq!(
        laid.len(),
        1,
        "труп под номером {number} никем не затёрт и не удвоен"
    );
    assert_eq!(
        laid[0].1, position_before,
        "в доме лежит место ТРУПА, а не нового жильца номера"
    );
    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![number],
        "новый жилец номера трупом не становится"
    );
}

/// **Труп, чей номер занят новым жильцом, обязан ЕХАТЬ В ПУШИ ПЕРЕСБОРКИ.** Номер освобождается
/// сразу и достаётся следующему телу (`{ДИЗ 0x516EB7..0x516ECC}`), на первом `spawnz` слот снова
/// занят — отбор трупов «пуст ли слот» молча выбрасывал труп из всех пушей (фигура вставала туда,
/// где тело стояло при ЗАГРУЗКЕ; `china_town` `_bus_turn.act` делает `disappear` + `spawnz` каждый
/// ход). Соседний тест читает дом мимо отбора; здесь — то, что реально уедет в рендер.
#[test]
fn a_corpse_whose_number_was_retaken_still_travels_in_the_rebuild_pushes() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some((number, sys_name)) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "controller")
        .map(|(number, placement)| (number, placement.sys_name.clone()))
    else {
        panic!("на h_house нет тела controller — таблица расстановки изменилась");
    };
    let fell_at = scene.body(number).position;

    scene.debug_kill_body(number, None);
    let laid = scene.debug_corpse_display(number);
    assert_eq!(laid.len(), 1, "смерть положила ровно один труп");
    let Some(drawn) = laid[0].0 else {
        panic!("труп {sys_name} не рисуется вовсе — проверять нечего");
    };

    // Пока номер свободен, труп в пушах есть — иначе следующая половина ничего не доказывает.
    assert!(
        scene
            .debug_rebuild_transforms()
            .iter()
            .any(|&(index, _, _)| index == drawn),
        "сразу после смерти труп обязан ехать в пушах пересборки"
    );

    // ...а теперь вступительная сцена отдаёт его номер новому телу.
    run_frames(&mut scene, 60);
    let new_tenant = scene
        .try_body(number)
        .map(|placement| placement.sys_name.clone());
    assert!(
        new_tenant.is_some_and(|name| name != sys_name),
        "освободившийся номер {number} обязан достаться кому-то новому — иначе тест ничего не \
         проверяет"
    );

    // ⚠️ Номер РИСУЕМОГО тела за эти кадры сдвинулся: список рисуемых плотный, и `disappear`
    // вынимает из него со сдвигом (`GameScene::undraw_bodies` доводит сдвиг и до дома трупа).
    // Спрашивать надо сегодняшний номер, а не снятый до исчезновения.
    let laid_now = scene.debug_corpse_display(number);
    assert_eq!(laid_now.len(), 1, "труп никем не затёрт и не удвоен");
    let Some(drawn_now) = laid_now[0].0 else {
        panic!("труп {sys_name} перестал рисоваться");
    };
    let pushed = scene
        .debug_rebuild_transforms()
        .into_iter()
        .find(|&(index, _, _)| index == drawn_now);
    let Some((_, position, _)) = pushed else {
        panic!(
            "труп выпал из пушей пересборки, как только его номер {number} занял новый жилец: \
             после пересборки его фигура уедет в точку загрузки"
        );
    };
    assert_eq!(
        position, fell_at,
        "в пуш уехало место ТРУПА, а не нового жильца номера"
    );
}

// 2. `alignment(...)` outlives the map

/// **Contract §4: a relation the script sets survives a level change.**
///
/// `recon-script-06` §Q5: in the original the faction manager `sub_576080()` is itself a global and
/// simply keeps what `sub_577D30` wrote.
#[test]
fn a_relation_the_script_set_survives_a_level_change() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    // `police` and `player` are enemies in the shipped `alignment.txt`; the shipped campaign makes
    // exactly this call itself (`alignment(police,player,neutral)`), and 112 `enemy`/53 `neutral`
    // calls besides.
    install_campaign(
        "strigger c4_peace = context(h_house,0) : alignment(police,player,friends).\n",
    );
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let before = scene.debug_alignment_relation("police", "player");
    run_frames(&mut scene, 20);
    assert_eq!(
        scene.debug_alignment_relation("police", "player"),
        Relation::Friend,
        "the act wrote into the LIVE table of the level it ran on (it read {before:?} before)"
    );
    drop(scene);

    let Ok(next) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };
    assert_eq!(
        next.debug_alignment_relation("police", "player"),
        Relation::Friend,
        "...and the freshly parsed alignment.txt of the NEXT level got it back"
    );
}

// 3. `level(X)` carries the party off the map

/// **Contract §6, and the acceptance of task C4's hardest half.**
/// `level(X)` не проходит ни одной проверки, поэтому триггер на входе сразу уводит отряд с
/// `h_house`. Меряются обе вещи: поле, куда акт положил запрос (`GameScene::pending_level_change`,
/// иначе ненаблюдаемое), и [`SceneCmd::Switch`] на следующем кадре. ⚠️ Переключение ГРУЗИТ
/// `china_town` по-настоящему, поэтому тест самый медленный в файле.
#[test]
fn the_verb_level_really_asks_for_another_map() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    // `{ДАН}` the shape of the shipped call, `_bartolomiu.act`: `addrec(...) & level(china_town)`.
    install_campaign("strigger c4_leave = context(h_house,0) : level(china_town).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    assert_eq!(
        scene.debug_pending_level_change(),
        None,
        "nothing yet asked"
    );

    let mut switched = false;
    for _ in 0..20 {
        let mut ctx = kdgame::testkit::ctx();
        // The request is parked by `pump_campaign` and served by the tail of the SAME `tick`, so a
        // frame that returns `Switch` is the frame the act ran on.
        if matches!(
            scene.tick(Duration::from_millis(50), &mut ctx),
            SceneCmd::Switch(_)
        ) {
            switched = true;
            break;
        }
    }
    assert!(
        switched,
        "`level(china_town)` must come back out of `tick` as a scene switch"
    );
    assert_eq!(
        scene.debug_pending_level_change(),
        None,
        "the request is TAKEN, so a destination that fails to load is not retried for ever"
    );
    // Slot 8 (`sub_549ED0`) remembers where the party came FROM -- the key the next level's spawner
    // looks its `entry_N` up by.
    assert_eq!(
        campaign::peek(|c| c.pending_entry().map(str::to_owned)).flatten(),
        Some("h_house".to_owned())
    );
}

// 4. `disable_level(X)` really shuts a way out

/// Walks the squad onto the nearest crossing patch, through the real pathfinder and the real walk —
/// the same steps a player makes with a click, and the same helper shape
/// `level::scene`'s own `h_houses_nearest_reachable_crossing_is_slot_1_to_china_town` uses.
fn walk_the_party_onto_a_crossing(scene: &mut GameScene) -> Option<usize> {
    use kdgame::logic::path::PassField;
    use kdgame::logic::transitions::CrossingPoints;

    let grid = scene.debug_grid()?.clone();
    let sealed = scene.debug_sealed_grid()?.clone();
    let (index, start) = scene
        .bodies()
        .find(|(_, placement)| placement.team == "player" && !placement.is_vehicle)
        .map(|(index, placement)| (index, placement.hex))?;
    let points = CrossingPoints::from_grid(&grid);
    let field = PassField::compute(&sealed, start, |_| None);
    let target = points
        .numbers()
        .flat_map(|slot| points.hexes(slot).to_vec())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .min()?
        .1;
    // Out of combat there is no move-point budget to run out of half way there.
    scene.debug_pin_combat_mode(Some(false));
    assert!(
        scene.debug_select(index),
        "the squad body must be selectable"
    );
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    for _ in 0..20_000 {
        if !scene.is_moving() {
            break;
        }
        scene.debug_advance_movement(Duration::from_millis(16));
    }
    assert!(!scene.is_moving(), "the walk must have finished");
    Some(scene.body(index).hex)
}

/// **`disable_level(X)` реально закрывает выход, `enable_level(X)` открывает снова.** Третий тест
/// `sub_5498A0` — кампанийного списка ЗАПРЕЩЁННЫХ уровней — доходит до места, откуда его
/// спрашивают. `{ДАН}` `exit_1` у `h_house` — `china_town`.
#[test]
fn disable_level_really_shuts_the_way_out_of_h_house() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    // No campaign at all yet: the exit must be open, which is the state a new game starts in
    // (`recon-script-06` §1 — the list of forbidden levels is empty on a new game).
    install_campaign("counter c4_unused = 0.\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(hex) = walk_the_party_onto_a_crossing(&mut scene) else {
        panic!("h_house offered no reachable crossing hex");
    };
    let open = scene.debug_party_exit();
    assert!(
        open.is_some(),
        "the party stands on crossing hex {hex} and nothing forbids the destination yet"
    );
    let slots_open = scene.debug_open_exit_slots();
    assert!(!slots_open.is_empty(), "the map declares exit zones");

    // ⛔ NOT `campaign::with(...)`: what is under test is the road, so the list is edited the only
    // way the game itself can edit it — by running the act.
    install_campaign("strigger c4_shut = on_start_turn : disable_level(china_town).\n");
    scene.debug_end_turn();
    run_frames(&mut scene, 20);
    assert!(
        campaign::peek(|c| c.is_blocked("china_town")).unwrap_or(false),
        "the act must have filed china_town as forbidden"
    );
    assert_eq!(
        scene.debug_party_exit(),
        None,
        "...and the party standing on that very patch may no longer leave through it"
    );
    assert!(
        !scene.debug_open_exit_slots().contains(&1),
        "crossing point 1 leads to china_town and is now shut"
    );

    // ...and the other half of slot 10 puts it back.
    install_campaign("strigger c4_open = on_start_turn : enable_level(china_town).\n");
    scene.debug_end_turn();
    run_frames(&mut scene, 20);
    assert!(
        scene.debug_party_exit().is_some(),
        "enable_level(china_town) reopens the same way out"
    );
}

// 5. `exp(N)` moves the fighters' experience

/// `exp(N)` — ≙ `PoL::GiveExpAct` `0x630B40` → `sub_526A20(total, 4)` → `sub_514190` per fighter.
/// Раздел имеет свою золотую таблицу в `logic::pol::act_world`; здесь меряется, что число доходит
/// до настоящего пула настоящего тела: на `h_house` отряд из одного (`player`), и он получает все
/// 600.
#[test]
fn the_verb_exp_really_moves_a_fighters_experience() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    install_campaign("strigger c4_reward = context(h_house,0) : exp(600).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let before: Vec<(String, Option<i32>)> = scene
        .bodies()
        .filter(|(_, placement)| placement.team == "player")
        .map(|(_, placement)| {
            (
                placement.sys_name.clone(),
                placement.experience.map(|experience| experience.exp),
            )
        })
        .collect();
    assert!(
        !before.is_empty(),
        "h_house must seat the player, or this test measures nothing"
    );
    run_frames(&mut scene, 20);
    let after: Vec<(String, Option<i32>)> = scene
        .bodies()
        .filter(|(_, placement)| placement.team == "player")
        .map(|(_, placement)| {
            (
                placement.sys_name.clone(),
                placement.experience.map(|experience| experience.exp),
            )
        })
        .collect();
    let share = 600 / i32::try_from(before.len()).expect("a squad fits in an i32");
    for ((name, was), (_, now)) in before.iter().zip(&after) {
        assert_eq!(
            *now,
            was.map(|value| value + share),
            "{name}: exp(600) over {} fighter(s) must add {share}",
            before.len()
        );
    }
}

// 7. Вербовка: `add_hero` сам вносит имя в реестр и доводит бойца до отряда

/// Сколько тел стоит сейчас за игрока.
fn squad_bodies(scene: &GameScene) -> Vec<String> {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone() && placement.team == "player")
        .map(|(_, placement)| placement.sys_name.clone())
        .collect()
}

/// **Приёмка правки по настоящему пути игры, без прямых вызовов `ScriptWorld`:** уровень, скрипт
/// кадрами, состав отряда до и после. Пока порт считал, что реестр допущенных пишет только
/// `force_add_hero`, тест краснел бы на каждом из двенадцати вербуемых героев: вступление
/// (`sub_5C62E0`) открывается проверкой реестра и отказывало всегда. `{ДИЗ}` поле `+9` = `1` в
/// обеих фабриках `PoL::HeroAct` — `0x62A2F5 push 1` и `0x5D1183 mov dword ptr [esi+8], 0x101`.
/// `bartolomiu` — стоит на `h_house` на фазе 0 `{ДАН}` и не игрок; шипнутая кампания вербует его
/// другим глаголом, но глагол от кандидата не зависит.
#[test]
fn add_hero_alone_brings_a_body_into_the_squad() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_join = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let before = squad_bodies(&scene);
    assert_eq!(
        before,
        ["player"],
        "на `h_house` за игрока стоит ровно одно тело -- строка `team=player` таблицы расстановки"
    );

    run_frames_answering(&mut scene, 20, true);

    let after = squad_bodies(&scene);
    assert!(
        after.contains(&"bartolomiu".to_owned()),
        "`add_hero(bartolomiu)` обязан довести тело до отряда; стало {after:?}"
    );
    assert!(
        kdgame::logic::squad::roster::peek(|roster| roster.allows("bartolomiu")),
        "и внести имя в реестр допущенных -- это и есть та самая правка"
    );
    kdgame::logic::squad::roster::reset();
}

/// Предел отряда — `sub_5C64B0`, ДВОЙНОЙ: 8 сущностей всего и **5 одной категории** (`{ДИЗ}`
/// `0x5C656D mov ecx,8` / `0x5C6572 mov edx,5` / `0x5C6577 cmovne ecx,edx`, оба сравнения `>=`).
/// Категория — байт `+108` = отрицание `cannot_dismiss`; `{ДАН}` `yes` ровно у одной строки из 166
/// — `player` ⇒ **на шипнутых данных предел 6: игрок плюс пять героев**, порог «всего 8» не
/// срабатывает никогда. Имена — гражданские строки `h_house` на фазе 0 `{ДАН}`, `cannot_dismiss`
/// пуст, они делят категорию с героями.
#[test]
fn the_squad_stops_at_six_because_of_the_per_kind_limit() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign(
        "strigger c4_crowd = context(h_house,0) : add_hero(bartolomiu) & add_hero(housewife) \
         & add_hero(housewife_a) & add_hero(housewife_b) & add_hero(teen) & add_hero(gaper) \
         & add_hero(downpeople) & add_hero(downpeople_b).\n",
    );
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    run_frames_answering(&mut scene, 80, true);

    // ⛔ Без этой проверки тест прошёл бы ВХОЛОСТУЮ: тело, которого на карте нет, тоже не попадёт
    // в отряд, и счёт сошёлся бы сам собой. Отказ обязан достаться тому, кто реально стоит рядом.
    let refused_is_really_there = scene
        .bodies()
        .any(|(_, placement)| placement.sys_name == "gaper" && !placement.is_gone());
    assert!(
        refused_is_really_there,
        "`gaper` обязан стоять на `h_house` -- иначе тест меряет не предел, а опечатку"
    );

    let after = squad_bodies(&scene);
    assert_eq!(
        after.len(),
        1 + kdgame::logic::squad::SQUAD_KIND_LIMIT,
        "игрок плюс пять -- шестой кандидат обязан получить отказ; стало {after:?}"
    );
    assert!(
        after.contains(&"player".to_owned()),
        "игрок сидит в СВОЕЙ категории и место в ней никому не отдаёт"
    );
    kdgame::logic::squad::roster::reset();
}

/// YOLO «Отряд больше шести»: та же толпа из восьми кандидатов, что в тесте выше, но с включённой галкой -- в отряд встают ВСЕ (игрок плюс восемь), и панелей аватарок столько же (первые шесть в первом столбике, остальные -- во втором). Без галки -- предел шесть, это держит тест выше.
#[test]
fn big_squad_option_lets_the_whole_crowd_in_and_gives_each_a_panel() {
    use kdgame::core::{config::BIG_SQUAD_KEY, yolo};
    use kdgame::logic::pol::world::ScriptWorld;
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign(
        "strigger c4_crowd = context(h_house,0) : add_hero(bartolomiu) & add_hero(housewife) \
         & add_hero(housewife_a) & add_hero(housewife_b) & add_hero(teen) & add_hero(gaper) \
         & add_hero(downpeople) & add_hero(downpeople_b).\n",
    );
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(true));
    run_frames_answering(&mut scene, 120, true);
    let after = squad_bodies(&scene);
    assert_eq!(
        after.len(),
        9,
        "игрок плюс восемь кандидатов; стало {after:?}"
    );
    assert_eq!(scene.debug_hud_monitor_bodies().len(), 9);

    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(false));
    let panels = scene.debug_hud_monitor_bodies();
    assert_eq!(panels.len(), 9, "выключение не скрывает бойцов: {panels:?}");
    kdgame::testkit::press_key(&mut scene, KeyCode::Digit9);
    assert_eq!(scene.debug_snapshot().selected, Some(panels[8]));

    let dismissed = ["downpeople_b", "downpeople", "gaper"];
    for name in dismissed {
        assert!(scene.squad_remove(name), "{name} должен уйти");
        assert!(
            !scene.squad_add(name),
            "{name} не должен вернуться без галки"
        );
    }
    assert_eq!(squad_bodies(&scene).len(), 6);
    assert_eq!(scene.debug_hud_monitor_bodies().len(), 6);

    yolo::set_thread_flag(BIG_SQUAD_KEY, Some(true));
    for name in dismissed {
        assert!(scene.squad_add(name), "{name} должен вернуться с галкой");
    }
    assert_eq!(scene.debug_hud_monitor_bodies().len(), 9);
    yolo::set_thread_flag(BIG_SQUAD_KEY, None);
    kdgame::logic::squad::roster::reset();
}

/// Аватарка бойца, вступившего ПОСЛЕ загрузки уровня: `job` на `china_town` `{ДАН}`, тройка
/// портретов есть: `Job.tga` / `Job_gray.tga` / `Job_dead.tga`. ⛔ Проверяется РАЗМЕР, не наличие
/// записи: `ensure_picture` кладёт прозрачную заглушку `1×1` на путь, который не смог открыть,
/// `is_some()` прошёл бы и с пропавшим файлом.
#[test]
fn a_hero_who_joins_later_gets_his_portrait_loaded() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_job = context(china_town,0) : add_hero(job).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };
    let normal =
        kdgame::level::hud::portrait_path("job", kdgame::level::hud::PortraitState::Normal);
    assert_eq!(
        scene.debug_picture_size(&normal),
        None,
        "до вступления портрет открывать незачем -- Джоб ещё не свой"
    );

    run_frames_answering(&mut scene, 20, true);

    assert!(
        squad_bodies(&scene).contains(&"job".to_owned()),
        "сперва он обязан вступить -- иначе тест меряет не портрет"
    );
    for state in [
        kdgame::level::hud::PortraitState::Normal,
        kdgame::level::hud::PortraitState::Gray,
        kdgame::level::hud::PortraitState::Dead,
    ] {
        let logical = kdgame::level::hud::portrait_path("job", state);
        let size = scene.debug_picture_size(&logical);
        assert!(
            size.is_some_and(|(w, h)| w > 1 && h > 1),
            "{logical}: портрет обязан открыться настоящей картинкой, а не заглушкой; стало {size:?}"
        );
    }
    kdgame::logic::squad::roster::reset();
}

/// Окно «Взять %s в команду?» и оба ответа. `{ПСК}` `sub_5C62E0`: `if (info[108] == 0 || noAsk ||
/// sub_5C71E0(msg)) sub_5C6780(v2, 4);` — вступление ПОД вопросом, «нет» его не выполняет; иначе
/// следующее предложение (оригинал повторяет его на каждом разговоре, `sub_5C6BF0`) было бы
/// невозможно.
#[test]
fn saying_no_to_the_recruit_question_keeps_the_hero_out() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_job = context(china_town,0) : add_hero(job).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };

    // Окно обязано подняться САМО, из акта: ни один кадр здесь не зовёт вербовку руками.
    let mut asked = None;
    for _ in 0..20 {
        run_frames(&mut scene, 1);
        if let Some(who) = scene.debug_recruit_question() {
            asked = Some(who.to_owned());
            break;
        }
    }
    assert_eq!(
        asked.as_deref(),
        Some("job"),
        "`add_hero(job)` обязан СПРОСИТЬ игрока, а не взять молча"
    );
    assert!(
        !squad_bodies(&scene).contains(&"job".to_owned()),
        "пока игрок не ответил, вступления быть не может"
    );

    answer_recruit(&mut scene, false);
    run_frames(&mut scene, 10);

    assert_eq!(scene.debug_recruit_question(), None, "ответ убирает окно");
    assert!(
        !squad_bodies(&scene).contains(&"job".to_owned()),
        "«нет» -- значит не вступает"
    );
    assert!(
        kdgame::logic::squad::roster::peek(|roster| roster.allows("job")),
        "но из реестра допущенных имя не вычёркивается: предложение обязано повториться позже"
    );
    kdgame::logic::squad::roster::reset();
}

/// **Замер владельца: «когда персонаж вступает в отряд, он говорит своё, а остальные откликаются» —
/// у порта не звучало ничего.** `sub_5287F0` шлёт новичку событие `46` (`come:`), обходит отряд и
/// шлёт `47` (`new:`) каждому, кроме него; каждый сам бросает кубик на процент из данных, прошедшие
/// реплики идут в ЕДИНСТВЕННУЮ последовательную очередь звука (`sub_444510` / `sub_44A6A0`). Это
/// ОЗВУЧКА строки `teammate` из `Scripts/species/sounds.txt`, не диалог и не скрипт. ⛔ Проверяется
/// ПОРЯДОК: первой — реплика новичка (`job/team_come`); путаница `46`/`47` даёт обратный. Путь
/// настоящий: `add_hero(job)`, окно, «да».
#[test]
fn a_hero_who_joins_speaks_first_and_the_squad_answers_after_him() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_job = context(china_town,0) : add_hero(job).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };
    assert!(
        scene.debug_voice_log().is_empty(),
        "до вербовки очередь реплик обязана быть пуста"
    );

    run_frames_answering(&mut scene, 30, true);
    assert!(
        squad_bodies(&scene).contains(&"job".to_owned()),
        "сперва он обязан вступить -- иначе тест меряет не реплики"
    );

    let log = scene.debug_voice_log();
    assert!(
        !log.is_empty(),
        "вербовка обязана поставить в очередь хотя бы реплику самого новичка: {log:?}"
    );
    // `come: job/team_come=100%` -- у Джоба сто процентов, значит эта реплика не может не выпасть.
    // {ДАН} строка `job` таблицы `teammate`.
    assert!(
        log[0].contains("job/team_come"),
        "первой обязана звучать реплика новичка «я в деле», а звучит {:?}",
        log[0]
    );
    assert!(
        log[1..].iter().all(|line| !line.contains("team_come")),
        "«я в деле» говорит только новичок; отклики -- это team_new: {log:?}"
    );
    assert!(
        log[1..].iter().all(|line| line.contains("team_new")),
        "остальные обязаны отвечать именно откликом `new:`: {log:?}"
    );
    kdgame::logic::squad::roster::reset();
}

/// Вторая половина: **отвечают ОСТАЛЬНЫЕ** откликом `new:`. `china_town` не годится: отряд туда
/// ПРИХОДИТ, откликаться некому. На `h_house` в команде `player` (`new: hacker/team_new=70%`), у
/// вербуемого `bartolomiu` своей колонки нет — всё прозвучавшее и есть отклик. Кубик детерминирован
/// (`rand()` MSVC без `srand()` стартует с зерна `1`, [`kdgame::logic::rng::CrtRand`]); проверяется
/// ПРИРОДА прозвучавшего, пустой список при иной раскладке — тоже верное поведение.
#[test]
fn the_squad_answers_a_newcomer_with_its_own_line() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_join = context(h_house,0) : add_hero(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    run_frames_answering(&mut scene, 30, true);
    assert!(
        squad_bodies(&scene).contains(&"bartolomiu".to_owned()),
        "сперва он обязан вступить -- иначе тест меряет не реплики"
    );

    let log = scene.debug_voice_log();
    assert_eq!(
        log,
        ["sounds/units/hacker/team_new.wav"],
        "Хакер обязан откликнуться -- при зерне `1` кубик `70 %` этой реплики выпадает"
    );
    assert!(
        log.iter().all(|line| line.contains("team_new")),
        "у `bartolomiu` своей колонки в `sounds.txt` нет: всё прозвучавшее обязано быть откликом \
         отряда, а не его собственной репликой -- {log:?}"
    );
    assert!(
        log.iter().all(|line| line.contains("hacker/")),
        "отвечать может только тот, кто в отряде уже стоит, а на `h_house` это Хакер: {log:?}"
    );
    kdgame::logic::squad::roster::reset();
}

/// Панель и цифровой ряд идут ОДНИМ порядком: у оригинала один список — `PersonIconMgr`
/// (`GameScreen+0x9C`), панель рисует его строки, `sub_569D80` индексирует их же. Тест давит
/// настоящую клавишу `1` и смотрит, КОГО выделило, а не спрашивает внутренний список.
#[test]
fn the_number_row_and_the_panel_agree_on_who_is_first() {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    install_campaign("strigger c4_job = context(china_town,0) : add_hero(job).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };
    run_frames_answering(&mut scene, 20, true);
    let squad = squad_bodies(&scene);
    assert!(
        squad.contains(&"job".to_owned()),
        "сперва Джоб обязан вступить -- иначе порядок мерить не на чем"
    );

    // ⚠️ На `china_town` тела игрока в расстановке нет (отряд туда ПРИХОДИТ), поэтому проверяется
    // главное свойство порядка: первая цифра зовёт первую строку панели, какой бы она ни была.
    let first_row = scene
        .debug_hud_monitor_bodies()
        .first()
        .copied()
        .expect("панель обязана иметь хотя бы одну строку");

    let mut ctx = kdgame::testkit::ctx();
    scene.on_event(
        UiEvent::Key {
            code: KeyCode::Digit1,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );

    assert_eq!(
        scene.selected(),
        Some(first_row),
        "клавиша `1` обязана выделить ПЕРВУЮ строку панели, а не первое тело расстановки"
    );
    kdgame::logic::squad::roster::reset();
}
