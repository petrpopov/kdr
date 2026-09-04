//! ⭐ **Task C4: the campaign's acts really change the level the player is looking at.**
//!
//! Contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//! Recon: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §6,
//! `docs/audit/recon-script-06-campaign.md` §Вопрос 2 and §Вопрос 6.
//!
//! # Why these tests are shaped the way they are
//!
//! `docs/REGLAMENT.md` §6 defect №1 — "written, proved, never called" — is exactly what session C
//! risked: tasks C1, C2 and C3 each wrote a mechanism, proved it with unit tests, and were reached
//! by nothing. A unit test of the same shape here would prove nothing new. So **no test in this file
//! calls a `ScriptWorld` method to make something happen.** Every one of them loads a REAL level,
//! runs REAL frames of [`GpuScene::tick`] — the same call the window loop makes — and then looks at
//! what the level became.
//!
//! The campaigns are the shipped ones wherever the shipped data has a case to point at (the `h_house`
//! opening scene is the whole of the first test). Where it does not, a campaign of exactly the
//! declarations one test needs is installed, in the same way `logic_pol_wiring.rs` already does —
//! but the level, the bodies and the frames stay real.
//!
//! Every test skips silently when the game directory is not mounted, like every other test of this
//! crate that reads shipped data.

use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR points at {base:?}, which holds no Scripts/acts"
    );
    there
}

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
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut last = SceneCmd::Continue;
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        last = scene.tick(Duration::from_millis(50), &mut ctx);
    }
    last
}

/// Ответить на модальное окно вербовки «Взять %s в команду?» — НАЖАТИЕМ КЛАВИШИ, а не вызовом
/// внутреннего метода: `docs/REGLAMENT.md` §6 дефект №9 («тест покрыл формулу, а не путь до неё»).
/// `Y` и `N` — те же скан-коды, что читает `QuestionBox::on_event` (слот 37, `sub_477370`).
fn answer_recruit(scene: &mut GameScene, yes: bool) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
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
/// ⭐ `R4a2`: тела, которое `disappear(X)` унёс с карты, в обходе уже НЕТ вовсе — слот реестра
/// освобождается вместе с телом. Отсеивать остаётся только труп: он лежит в своей записи
/// помеченным ([`GameScene::bodies`] его выдаёт, [`PopulationPlacement::is_gone`] отвечает «да»).
fn standing(scene: &GameScene) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone())
        .count()
}

/// ...and how many of them are the map's `team = enemy` rows — the column
/// `Scripts/Spawn/<level>.txt` spells, which is what
/// `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §6 counts as «враждебных».
fn hostile(scene: &GameScene) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone() && placement.team == "enemy")
        .count()
}

// ---------------------------------------------------------------------------
// 1. ⭐ the acceptance of the whole session: the opening scene of `h_house`
// ---------------------------------------------------------------------------

/// ⭐ **The first scene of the game really changes who stands on the map.**
///
/// `[ДАН]` `__sys.act:44` — `strigger start_game = context(h_house,0) & hero(player) : … &
/// first_scene_act.`, and `first_scene_act` opens with
///
/// ```text
/// disappear(controller) & disappear(controller_n) & disappear(controller_w)
///   & disappear(controller_w_n) & disappear(patrol_drone)
/// & spawnz(armored_vechicle) & spawnz(specops) & spawnz(specops_1)
///   & spawnz(specops_2) & spawnz(specops_3)
/// ```
///
/// `recon-script-09` §6.1/§6.2 counts what that does: the player sees 17 bodies, 7 of them hostile;
/// the scene takes ALL SEVEN hostiles off (`disappear(controller)` alone takes both the light and
/// the medium one) and puts TWELVE down (`armored_vechicle` 2, `specops` **7** — its `sys_id` names
/// two rows of the table — `specops_1/2/3` one each), leaving 22 bodies of which 12 are hostile.
///
/// Nothing here calls a script verb. The level is loaded, frames are run, and the map is counted
/// before and after — the whole chain is under test at once: the level announcement, the
/// `context`/`hero` conditions, the trigger, the act queue, `ScriptWorld::disappear` and
/// `ScriptWorld::spawn_by_sys_id`, and the population bookkeeping behind both.
#[test]
fn the_opening_scene_of_h_house_really_swaps_the_cast() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
    // Кого именно уносит сцена — по имени, а не по счёту: ниже проверяется, что ни одного из них
    // на карте не осталось.
    // ⛔ Все ПЯТЬ имён, а не четыре: `patrol_drone` пропускался, и его исчезновение тест не
    // проверял вовсе. Счёт точный, а не «больше нуля»: `recon-script-09` §6.1 говорит, что сцена
    // уносит ВСЕХ СЕМЕРЫХ враждебных, — а «больше нуля» прошло бы и на одном теле.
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
    // `say`/`run` verbs behind them are stubs that finish at once. Sixty frames is three seconds of
    // game time -- far more than the queue needs, and short enough to stay a fast test.
    run_frames(&mut scene, 60);

    assert_eq!(
        (standing(&scene), hostile(&scene)),
        (22, 12),
        "recon-script-09 §6.2: after `first_scene_act` 22 bodies stand, 12 of them hostile"
    );
    // ⭐ `R4a1`: здесь проверялось, что снятые тела ПОМЕЧЕНЫ, а не удалены, — «индексы остальных
    // не должны сдвинуться». Свойство никуда не делось, но проверяется теперь прямо: тело
    // адресуется номером слота реестра, `disappear` слот освобождает, и никакой сдвиг соседей
    // при этом невозможен по устройству.
    //
    // ⭐ `R4a2`: помеченных тел не бывает вовсе — исчезновение снимает запись вместе с телом
    // (`sub_5C6960` → `sub_51F590`, «удаление из реестра ЕСТЬ уничтожение объекта»).
    let doomed_after = scene
        .bodies()
        .filter(|(_, placement)| doomed.contains(&placement.sys_name.as_str()))
        .count();
    assert_eq!(
        doomed_after, 0,
        "все пять `disappear` унесли своих: обход не имеет права выдать ни одного из них"
    );
}

/// ⭐ **`R4b`, тест 4: труп переживает выдачу его прежнего номера новому телу и не путается с ним.**
///
/// Живёт тут, а не в своём файле, потому что нужна ровно эта сцена: `first_scene_act` делает пять
/// `disappear` и пять `spawnz`, то есть освобождает семь номеров и тут же раздаёт их двенадцати
/// новым телам. Другого места, где номер переиспользуется САМ, у порта нет.
///
/// Дом трупа — СПИСОК, а не таблица по номеру, ровно поэтому. `[ДИЗ 0x516EB7..0x516ECC]`
/// добавление отдаёт первый свободный слот начиная с единицы, метки поколения нет ни одного бита;
/// у оригинала спутать труп с новым жильцом нельзя по устройству — труп лежит не в реестре
/// сущностей, а в СКЛАДЕ СЦЕНЫ, у которого своя независимая нумерация (`sub_401460`,
/// `docs/audit/2026-08-23-registry-04-death.md` §3.3: «три независимых списка, три независимых
/// нумерации»). Реализация, которая держала бы дом отображением «номер → труп», здесь красная:
/// новый жилец номера либо затёр бы труп, либо ответил бы вместо него.
#[test]
fn a_corpse_outlives_the_reuse_of_the_number_it_had() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐ **`R4d`: труп, чей номер уже занят новым жильцом, обязан ЕХАТЬ В ПУШИ ПЕРЕСБОРКИ.**
///
/// ⛔ Дефект, найденный проверкой `R4c`: отбор трупов для всех сборщиков пересборки спрашивал «пуст
/// ли слот с этим номером». После `R4c` номер освобождается сразу и достаётся следующему созданному
/// телу (`[ДИЗ 0x516EB7..0x516ECC]`), так что на первом же `spawnz` слот снова занят — и труп молча
/// выпадал из всех пушей. Пересборка после этого ставила его фигуру туда, где тело стояло при
/// ЗАГРУЗКЕ карты. На `china_town` `_bus_turn.act` делает `disappear` + `spawnz` каждый ход.
///
/// Соседний тест (`a_corpse_outlives_the_reuse_of_the_number_it_had`) этого не видел: он читает дом
/// напрямую, мимо отбора. Здесь спрашивается то, что реально уедет в рендер.
#[test]
fn a_corpse_whose_number_was_retaken_still_travels_in_the_rebuild_pushes() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

// ---------------------------------------------------------------------------
// 2. `alignment(...)` outlives the map
// ---------------------------------------------------------------------------

/// ⭐ **Contract §4: a relation the script sets survives a level change.**
///
/// `recon-script-06` §Q5: in the original the faction manager `sub_576080()` is itself a global and
/// simply keeps what `sub_577D30` wrote. This port re-parses `Scripts/Logic/alignment.txt` on every
/// level load, so the campaign keeps a log and the loader replays it
/// (`GameScene::replay_alignment_overrides`).
///
/// The act runs on `h_house`, through a real frame; the check is made on a level loaded
/// AFTERWARDS — a second `GameScene`, built from scratch out of the same files.
#[test]
fn a_relation_the_script_set_survives_a_level_change() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

// ---------------------------------------------------------------------------
// 3. `level(X)` carries the party off the map
// ---------------------------------------------------------------------------

/// ⭐ **Contract §6, and the acceptance of task C4's hardest half.**
///
/// `level(X)` passes no check of any kind (`recon-script-06` §Q2), so a trigger that fires on entry
/// takes the party off `h_house` at once. Two things are measured, and both are needed: the field
/// the act parked its request in (`GameScene::pending_level_change`, otherwise unobservable), and
/// the [`SceneCmd::Switch`] the frame after it returns — a scene really replacing itself.
///
/// ⚠️ The switch LOADS `china_town` for real, which is why this test is the slow one in the file.
#[test]
fn the_verb_level_really_asks_for_another_map() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    // `[ДАН]` the shape of the shipped call, `_bartolomiu.act`: `addrec(...) & level(china_town)`.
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

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut switched = false;
    for _ in 0..20 {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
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

// ---------------------------------------------------------------------------
// 4. `disable_level(X)` really shuts a way out
// ---------------------------------------------------------------------------

/// Walks the squad onto the nearest crossing patch, through the real pathfinder and the real walk —
/// the same steps a player makes with a click, and the same helper shape
/// `level::scene`'s own `h_houses_nearest_reachable_crossing_is_slot_1_to_china_town` uses.
///
/// Answers the hex it ended on. Nothing here is script-related; it exists so the exit test below
/// can ask [`GameScene::debug_party_exit`] a question that is not vacuously `None`.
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

/// ⭐ **`disable_level(X)` really shuts the way out, and `enable_level(X)` opens it again.**
///
/// This is the third test of `sub_5498A0` — the campaign's list of FORBIDDEN levels — reaching the
/// place it is asked from. Until C4 the port had no script runtime and treated every exit
/// `levels.txt` declares as open, which is why the airlocks of `_monorail.act`/`_airbus.act` and
/// `__sys.act:591`'s `disable_level(spaceport)` never shut.
///
/// The party is walked onto `h_house`'s crossing patch first, so the question
/// [`GameScene::debug_party_exit`] answers is the one the `Enter` key asks. `[ДАН]` `h_house`'s
/// `exit_1` is `china_town`.
#[test]
fn disable_level_really_shuts_the_way_out_of_h_house() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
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

// ---------------------------------------------------------------------------
// 5. `exp(N)` moves the fighters' experience
// ---------------------------------------------------------------------------

/// ⭐ `exp(N)` — ≙ `PoL::GiveExpAct` `0x630B40` → `sub_526A20(total, 4)` → `sub_514190` per fighter.
///
/// The split itself has a golden table of its own in `logic::pol::act_world`; what is measured here
/// is that the number reaches a real body's real pool on a real map. `h_house` starts with a squad
/// of one (`player`), so that one fighter takes the whole 600.
#[test]
fn the_verb_exp_really_moves_a_fighters_experience() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

// ---------------------------------------------------------------------------
// 7. ⭐ Вербовка: `add_hero` сам вносит имя в реестр и доводит бойца до отряда
// ---------------------------------------------------------------------------

/// Сколько тел стоит сейчас за игрока.
fn squad_bodies(scene: &GameScene) -> Vec<String> {
    scene
        .bodies()
        .filter(|(_, placement)| !placement.is_gone() && placement.team == "player")
        .map(|(_, placement)| placement.sys_name.clone())
        .collect()
}

/// ⭐⭐ **Приёмка правки 2026-08-20, по настоящему пути игры и без единого прямого вызова
/// `ScriptWorld`.** Уровень загружается, скрипт исполняется кадрами, состав отряда считается до
/// и после.
///
/// Пока порт держал, что реестр допущенных пишет только `force_add_hero`, этот тест был бы красным
/// на любом из двенадцати вербуемых героев кампании: вступление (`sub_5C62E0`) открывается
/// проверкой реестра и отказывало всегда. `[ДИЗ]` поле `+9` равно `1` в обеих фабриках
/// `PoL::HeroAct` — `0x62A2F5 push 1` и `0x5D1183 mov dword ptr [esi+8], 0x101`.
///
/// `bartolomiu` взят потому, что он стоит на `h_house` при фазе 0 `[ДАН]` и не является игроком;
/// шипнутая кампания вербует его не этим глаголом, но глагол от личности кандидата не зависит.
#[test]
fn add_hero_alone_brings_a_body_into_the_squad() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// Предел отряда — `sub_5C64B0`, и он ДВОЙНОЙ: 8 сущностей всего и **5 одной категории**
/// (`[ДИЗ]` `0x5C656D mov ecx,8` / `0x5C6572 mov edx,5` / `0x5C6577 cmovne ecx,edx`, оба
/// сравнения `>=`).
///
/// Категория — байт `+108`, то есть отрицание колонки `cannot_dismiss`, и `[ДАН]` `yes` там стоит
/// ровно у одной строки из 166 — у `player`. ⇒ **на шипнутых данных предел = 6: игрок плюс пять
/// героев**, а порог «всего 8» не срабатывает никогда. Это и то, что владелец помнит по оригиналу
/// («максимум хакер + 5 бойцов»), и то, что говорит текст отказа «не более шести».
///
/// Все имена — гражданские строки `h_house` при фазе 0 `[ДАН]`; у них `cannot_dismiss` пуст,
/// значит они делят категорию с героями.
#[test]
fn the_squad_stops_at_six_because_of_the_per_kind_limit() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐ Аватарка бойца, вступившего ПОСЛЕ загрузки уровня.
///
/// `load_portraits` пробегает расстановку один раз, на загрузке, и берёт только тела, которые уже
/// в команде игрока. Боец, вступивший позже скриптом, не попадал ни в один список ресурсов — и
/// владелец 2026-08-20 увидел ровно это: «у Джоба в HUD нет аватарки, и в инвентаре тоже нет».
///
/// `job` берётся на `china_town`, потому что там он и стоит `[ДАН]`, и потому что его тройка
/// портретов в поставке есть: `Job.tga` / `Job_gray.tga` / `Job_dead.tga`.
///
/// ⛔ Проверяется РАЗМЕР, а не наличие записи: `ensure_picture` кладёт прозрачную заглушку `1×1`
/// на путь, который открыть не смог, поэтому тест на `is_some()` прошёл бы и с пропавшим файлом.
#[test]
fn a_hero_who_joins_later_gets_his_portrait_loaded() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐ Окно «Взять %s в команду?» и оба его ответа.
///
/// Владелец 2026-08-20: «такое окно появляется у всех персонажей, которых можно взять в команду, и
/// если нажмёшь Нет — персонаж не присоединяется».
///
/// `[ПСК]` `sub_5C62E0`: `if (info[108] == 0 || noAsk || sub_5C71E0(msg)) sub_5C6780(v2, 4);` —
/// вступление стоит ПОД вопросом, поэтому «нет» его просто не выполняет.
///
/// Отдельно проверяется, что «нет» НЕ вычёркивает имя из реестра допущенных: у оригинала реестр
/// пишет сам акт (поле `+9`), а спрашивает уже вступление — разные шаги. Без этого следующее
/// предложение (оригинал повторяет его на каждом разговоре, `sub_5C6BF0`) было бы невозможно.
#[test]
fn saying_no_to_the_recruit_question_keeps_the_hero_out() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐ **Замер владельца 2026-08-20: «когда персонаж вступает в отряд, он говорит своё, а
/// остальные откликаются» — у порта не звучало ничего.**
///
/// Устройство снято с оригинала (`docs/audit/recon-recruit-phrases.md`): это не диалог и не
/// скрипт, а ОЗВУЧКА строки `teammate` таблицы `Scripts/species/sounds.txt`. `sub_5287F0` шлёт
/// новичку событие `46` (`come:`), затем обходит отряд и шлёт `47` (`new:`) каждому, кроме него;
/// каждый сам бросает свой кубик на процент из данных, и прошедшие реплики выстраиваются в
/// ЕДИНСТВЕННУЮ последовательную очередь звука (`sub_444510` / `sub_44A6A0`).
///
/// Идёт настоящим путём вербовки: акт `add_hero(job)`, окно, ответ «да».
///
/// ⛔ Проверяется ПОРЯДОК, а не факт: первой обязана прозвучать реплика самого новичка
/// (`job/team_come`), остальные — только после неё. Ошибка «`46`/`47` перепутаны» (единственное
/// место отчёта, снятое с псевдокода) даёт ровно обратный порядок и ловится этим тестом.
#[test]
fn a_hero_who_joins_speaks_first_and_the_squad_answers_after_him() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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
    // [ДАН] строка `job` таблицы `teammate`.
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

/// ⭐ Вторая половина того же замера: **отвечают ОСТАЛЬНЫЕ**, и отвечают откликом `new:`.
///
/// `china_town` для этого не годится — отряд туда ПРИХОДИТ, и в расстановке карты своих тел нет,
/// так что откликаться там некому. На `h_house` в команде игрока стоит `player` (Хакер), у него в
/// строке `teammate` есть `new: hacker/team_new=70%`, а у вербуемого `bartolomiu` собственной
/// колонки в `sounds.txt` нет вовсе — значит всё, что прозвучит, это и есть отклик.
///
/// ⭐ Кубик детерминирован: `rand()` MSVC без `srand()` стартует с зерна `1`
/// ([`kdgame::logic::rng::CrtRand`]), поэтому «выпало или нет» здесь — воспроизводимый факт, а не
/// случайность. Тест проверяет ПРИРОДУ прозвучавшего, а не само его наличие: при иной раскладке
/// кубика список окажется пуст, и это тоже верное поведение.
#[test]
fn the_squad_answers_a_newcomer_with_its_own_line() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

/// ⭐ Панель и цифровой ряд обязаны идти ОДНИМ порядком.
///
/// Владелец 2026-08-20, после первой правки порядка: «в HUD да, а кнопки вызова поменялись
/// местами: чтобы активировать хакера, пришлось нажать 2, а для Джоба 1, хотя должно быть
/// наоборот».
///
/// У оригинала это буквально один список — `PersonIconMgr` (`GameScreen+0x9C`): панель рисует его
/// строки, а `sub_569D80` индексирует их же. Двух порядков там нет.
///
/// Тест давит настоящую клавишу `1` и смотрит, КОГО выделило, а не спрашивает внутренний список.
#[test]
fn the_number_row_and_the_panel_agree_on_who_is_first() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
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

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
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
