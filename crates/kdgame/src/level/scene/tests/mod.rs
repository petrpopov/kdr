//! Тесты сцены: разложены по областям, общие помощники — здесь.

use super::*;
use crate::data::level::basis::BasisVertex;
use crate::data::level::document::{EffectPlacement, ObjectPlacement};
use crate::level::gpu::StageSource;
use crate::level::shader::{BlendFactor, BlendMode};
use crate::logic::grid::{Hex, HexProperty};
use crate::logic::pol::world::ScriptWorld;
use crate::logic::registry::{
    ANY_PLACE, KIND_PEOPLE, KIND_VEHICLE, PLACE_ON_MAP, TEAM_PLAYER_SQUAD,
};
use skin_ui::audio::SilentPlayer;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis_mesh::mesh::{Mesh, MeshNode, RawPiece};
use vis_mesh::RenderPiece;

mod active_item;
mod ai_approach;
mod ai_behaviour_a;
mod ai_behaviour_b;
mod ai_brawl;
mod ai_rearm;
mod blast_objects;
mod blast_report;
mod bodies;
mod body_skin;
mod breakage;
mod bullet_trace;
mod burst_timing;
mod camera;
mod cells;
mod concurrent_orders;
mod console;
mod console_commands;
mod containers;
mod cursor_mesh;
mod cutscene_input;
mod death;
mod debug_port;
mod difficulty;
mod disarmed_driver;
mod doors;
mod first_phrase;
mod floor_height;
mod god_mode;
mod grid_overlay;
mod hero_return;
mod hex_inspector;
mod hidden_turn;
mod implant_extraction;
mod input;
mod items_and_stance;
mod keymap;
mod level_exit;
mod line_of_fire;
mod loading;
mod machine_fire;
mod misc;
mod movement;
mod patrol_tech;
mod pools;
mod prison_gates;
mod push_ally;
mod ranks;
mod rebuild_cost;
mod save_content;
mod save_restore;
mod scene_dump;
mod selection_and_vision;
mod shots;
mod squad_group;
mod stall_and_curtain;
mod stun;
mod throw_and_destruction;
mod tony_join;
mod treatment_approach;
mod turns;
mod ui_hero_info;
mod ui_menus_journal;
mod ui_screens;
mod ui_textbox_scroll;
mod undo_move;
mod unit_inv_keys;
mod voices;
mod walkers;
mod world;

fn identity() -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

/// Корпусные проверки сцены: проводка перехода между картами (`GameScene::go_through_exit`, цифровые клавиши `on_event`); логика решения (`resolve_exit`) покрыта в `tests/logic_transitions.rs`, здесь доказывается лишь, что сцена её зовёт и действует по ответу.
use crate::test_support::paths::game_dir;

/// [`real_h_house`] для любого поставочного уровня (`prison` — отряд из нескольких бойцов — наряду с `h_house`). Закрепляет зерно генератора на текущем потоке ДО загрузки.
/// Живая игра сеет генератор часами, как движок (`crate::logic::rng`), и расставляет тела по-новому каждый запуск; проверке «боец стоит в клетке N» нужна ОДНА раскладка. Число ничего не значит, лишь не меняется; [`level_population_seed`] взят, чтобы раскладка совпала с той, на которой проверки писались.
fn pin_level_rng(name: &str) {
    crate::logic::rng::pin_seed(Some(level_population_seed(name)));
}

fn real_level(name: &str) -> GameScene {
    let base = game_dir(); // нет установки — паника с понятным текстом (см. test_support::paths)
    pin_level_rng(name);
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, name).unwrap_or_else(|error| panic!("{name} must load: {error}"))
}

fn real_h_house() -> GameScene {
    real_level("h_house")
}

/// Кампания БЕЗ триггеров — для проверок кольца и паузы. Гейт хода (`sub_510260`) держит кольцо, пока очередь актов непуста, а вступительные триггеры поставочных карт её ДЕРЖАТ: `first_scene_act` на h_house (~26 с), `pol_bus_01_spawn` на police_dept (катсцена с репликой, ждущей игрока).
/// Шов [`crate::logic::pol::runtime::install`] ставит потоку рантайм без триггеров: очередь пуста, гейт открыт, кольцо тикает каждый кадр. Живую связку «гейт + настоящая кампания» меряет [`a_busy_campaign_queue_holds_the_turn_ring_and_releases_it_when_the_scene_ends`].
fn install_triggerless_campaign() {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
}

/// Уровень загружен с кампанией поставки, теперь она меняется на пустую ([`install_triggerless_campaign`]) — тело, вещи и раскладка остаются те, что дала загрузка, а очередь актов пустеет.
/// Нужна каждой проверке ВВОДА в обычной игре: вступительные триггеры поставочных карт (`first_scene_act` на h_house, стартовые сцены china_town и h_sandbox) ставят акты уже при загрузке, а пока очередь непуста, форма игрока не тикается вовсе — ни клавиш, ни клика по карте ({ДИЗ 0x510260}, [`GameScene::game_form_held_by_script`]).
fn quiet_after_load() {
    install_triggerless_campaign();
}

/// Кампания из ОДНОГО триггера поставки — `strigger start_game` из `Scripts/acts/__sys.act` без хвоста `& first_scene_act`: три `addrec` наполняют журнал за первые кадры и очередь пустеет, а вступительная катсцена, под которой клавиши мертвы ([`quiet_after_load`]), не начинается. Строка берётся из файла, а не переписывается. Ставить ДО загрузки уровня.
fn install_start_game_records_only() {
    let assets = Assets::new(game_dir());
    let text = std::fs::read(assets.asset("Scripts/acts/__sys.act"))
        .expect("Scripts/acts/__sys.act must be readable");
    let text = String::from_utf8_lossy(&text);
    let line = text
        .lines()
        .find(|line| line.starts_with("strigger start_game"))
        .expect("__sys.act must declare `strigger start_game`");
    let records = line
        .strip_suffix(" & first_scene_act.")
        .expect("start_game must end with `& first_scene_act.`");
    let mut runtime = crate::logic::pol::runtime::PolRuntime::from_sources(vec![(
        "start_game.act".to_owned(),
        format!("{records}.\n").into_bytes(),
    )]);
    runtime.load_data(&assets);
    crate::logic::pol::runtime::install(runtime);
}

/// Выбирает первое тело с `wisdom` из `people.txt` выше нуля и отвечает им: три поставочные строки несут `wisdom 0`, и по `sub_566F50` (`cmp eax, esi; jle`, строго больше) такое тело не откроет даже дверь с порогом `0`.
fn select_a_body_with_wisdom(scene: &mut GameScene) -> i32 {
    let Some((index, wisdom)) = scene
        .bodies()
        .map(|(index, placement)| (index, placement.wisdom))
        .find(|(_, wisdom)| *wisdom > 0)
    else {
        return 0;
    };
    scene.world.selected = Some(index);
    wisdom
}

// Переход между картами по КОНЦУ ХОДА (дефект: боец на точках перехода отдаёт ход, а вместо смены карты идёт ход AI). Замер: боец доходит до гекса `783`, `Joint` = `0x1`, `shared_joint_mask` по отряду `0x1`, `resolve_exit(h_house, 1)` — `Arrives{china_town}`:
// условие достигалось ПОЛНОСТЬЮ, а `go_through_exit` не звался ни разу — единственным вызывающим был `Shift`+цифра, приём порта, а не конец хода. Гипотезы «условие не достигается» и «гейт боя гасит молча» отпали замером.

/// Ведёт отряд h_house (одно тело, `tests/logic_squad.rs`) на ближайший достижимый гекс стыка ТЕМ ЖЕ путём, что игрок: выделить, назначить цель, дать ходьбе доиграть. Возвращает гекс и его маску `Joint`.
/// Бой снимается принудительно ([`GameScene::debug_pin_combat_mode`]): вне боя очки движения не списываются (`logic::movement`), маршрут через полкарты доигрывает целиком и тест не зависит от того, кого видит боец на старте.
fn walk_the_party_onto_a_crossing(scene: &mut GameScene) -> Option<(usize, u32)> {
    let grid = scene.world.grid.clone()?;
    let sealed = scene.world.sealed_grid.clone()?;
    let (index, start) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.team == squad::PLAYER_TEAM && placement.section == Section::People
        })
        .map(|(index, placement)| (index, placement.hex))?;
    let points = CrossingPoints::from_grid(&grid);
    let field = PassField::compute(&sealed, start, |_| None);
    let target = points
        .numbers()
        .flat_map(|slot| points.hexes(slot).to_vec())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .min()?
        .1;
    scene.debug_pin_combat_mode(Some(false));
    assert!(
        scene.debug_select(index),
        "the squad body must be selectable"
    );
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    // Кадры по 16 мс с запасом: h_house 68×63, ходьба может пересечь большую часть.
    for _ in 0..20_000 {
        if !scene.is_moving() {
            break;
        }
        scene.debug_advance_movement(Duration::from_millis(16));
    }
    assert!(!scene.is_moving(), "the walk must have finished");
    let hex = scene.body(index).hex;
    let mask = grid
        .hexes
        .get(hex)
        .and_then(|hex| grid.property_of(hex))
        .map_or(0, |property| property.joint);
    Some((hex, mask))
}

// `N2.5`: четыре прохода `sub_566740`.

/// Первая техника карты, которую можно записать в отряд, — на `h_house` `patrol_drone`.
fn a_vehicle_of(scene: &GameScene) -> Option<usize> {
    scene
        .world
        .entities
        .walk(
            registry::KIND_VEHICLE,
            registry::ANY_TEAM,
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
}

// Досрочные возвраты sub_5C39D0/sub_5C3AE0.

/// Первый боец отряда — САМЫЙ МАЛЕНЬКИЙ номер слота на карте: реестр уровня сажает отряд первым, население после (`load_population`, `{ДИЗ 0x5107C0}`).
fn a_squad_body_of(scene: &GameScene) -> usize {
    scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house стоит отряд из одного бойца")
}

// Убитые не воскресают: убил торговца на `china_town`, ушёл на `h_house`, вернулся — торговец стоял живым. Путь каждой проверки НАСТОЯЩИЙ: карта грузится целиком, переход — [`GameScene::arrive_at_named_level`],
// смерть — [`Self::debug_kill_body`] (путь выстрела и взрыва минус прицеливание, оповещение `3` доходит до [`Self::respawner_hears_a_death`] и кампании).
// ⛔ Шапка обязательна: синглтоны (`campaign`, `pol::runtime`, `kills`) живут на потоке теста, состав запуска должен быть явным (как в `r6_h_house_with_a_bus`).

fn kdr44_reset() {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::kills::reset_for_tests();
}

/// Сколько тел с этим `sys_name` стоит на карте.
fn kdr44_count(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .count()
}

/// Сколько тел ставит строка `street_trader` (`quantity = 2`, `Scripts/Spawn/china_town.txt`) на заводской сложности: `total = ceil(2 * 0.8) = 2` ([`crate::logic::spawn_runtime::Difficulty::Reality`] — умолчание `game.type`).
fn kdr44_reach_china_town() -> Option<(GameScene, Vec<usize>)> {
    kdr44_reset();
    let mut first_house = real_h_house();
    let Some(china) = first_house.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let traders: Vec<usize> = china
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "street_trader")
        .map(|(number, _)| number)
        .collect();
    assert_eq!(
        traders.len(),
        2,
        "СТЕНД НЕ СОБРАЛСЯ: `street_trader` обязан ставить двух тел на заводской сложности"
    );
    Some((china, traders))
}

/// Уйти на `h_house` и вернуться на `china_town` — полный круг владельца.
fn kdr44_round_trip(mut china: GameScene) -> GameScene {
    let Some(mut house) = china.arrive_at_named_level("h_house", None) else {
        panic!("h_house must load as a named-level destination");
    };
    let Some(china_again) = house.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    china_again
}

// Смерть члена фракции и отношения к игроку (`recon/annotations/kdgame-kdr112.jsonl`): отношения пишет ровно один писатель (`sub_577D30`), и зовёт его только скриптовый акт `alignment()` (`sub_631CD0`);
// реакция кампании на убийства поимённая (`kill_lor` → bar_guard, `kill_deny` → синдикат + bar_guard), не по фракции. Проверки гоняют НАСТОЯЩУЮ кампанию (поставочные акты), карту freezone и смерть — дверь [`Self::debug_kill_body`].

fn kdr112_reset() {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::kills::reset_for_tests();
}

/// Свободная зона с приехавшим отрядом. Отряд берётся с `h_sandbox` (там есть строка `team = player`), а не с `h_house`: вход на `h_house` взводит `start_game` (`__sys.act:44`) — интро-сцену со штурмом, чьи `say` ждут закрытия диалога игроком.
/// Это ДОЛГИЙ акт в голове ГЛОБАЛЬНОЙ очереди (переживает смену карты), планировщик (`crate::logic::pol::sched`) пускает ТОЛЬКО голову: пока интро не доиграло, никакой `alignment` не исполнится, а в headless-прогоне диалог некем закрыть.
fn kdr112_reach_freezone() -> Option<GameScene> {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    assert!(
        !house.squad().is_empty(),
        "СТЕНД НЕ СОБРАЛСЯ: h_sandbox обязан дать отряд из своей строки team=player"
    );
    let Some(mut freezone) = house.arrive_at_named_level("freezone", None) else {
        panic!("freezone must load as a named-level destination");
    };
    // Выхода h_sandbox→freezone в levels.txt нет — прилёт без точки пересечения; важно, что отряд сел (строк team=player в freezone.txt нет, единственный «player» на карте — приехавший).
    kdr112_settle(&mut freezone, 100);
    Some(freezone)
}

/// Гнать живые кадры уровня, пока очередь актов кампании не опустеет (с потолком).
fn kdr112_settle(scene: &mut GameScene, max_frames: usize) {
    use skin_ui::scene::SceneCtx;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..max_frames {
        let idle =
            crate::logic::pol::runtime::with(&scene.level.assets, |rt| rt.queue().is_empty());
        if idle {
            return;
        }
        let _ = scene.tick(std::time::Duration::from_millis(50), &mut ctx);
    }
    panic!("очередь актов не опустела за {max_frames} кадров -- долгая сцена не доиграла");
}

/// Единственное тело с этим `sys_name` — Lor на freezone один (`Spawn/freezone.txt`, `quantity 1`).
fn kdr112_body(scene: &GameScene, sys_name: &str) -> usize {
    let found: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .collect();
    assert_eq!(
        found.len(),
        1,
        "СТЕНД НЕ СОБРАЛСЯ: тело {sys_name:?} на карте обязано быть одно, а их {}",
        found.len()
    );
    found[0]
}

/// Любое тело ЧУЖОЙ стороны — стрелять в Лора будет солдат синдиката. Убийца без фракции (дрон: `ai.txt` не даёт машинам подкоманды) — писать `sub_575330` нечего, тест изолирует СКРИПТОВЫЙ гейт `on_kill` (сторона 4).
/// Чужой С фракцией (рядовой убил героя → постоянная вражда пары фракций) — `tests/logic_alignment_runtime.rs` (`a_subteam_kill_of_a_named_hero_enemies_the_two_factions`).
fn kdr112_an_enemy(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            crate::logic::turn::side_of_team(&placement.team)
                == Some(crate::logic::turn::Side::Enemy)
                && placement.subteam.is_empty()
        })
        .map(|(number, _)| number)
        .expect("СТЕНД НЕ СОБРАЛСЯ: на freezone стоят дроны стороны enemy без подкоманды")
}

/// Что кампания НАПИСАЛА в таблицу отношений за партию — [`crate::logic::campaign::Campaign::alignment_overrides`].
fn kdr112_overrides() -> Vec<(String, String, alignment::Relation)> {
    crate::logic::campaign::peek(|campaign| campaign.alignment_overrides().to_vec())
        .unwrap_or_default()
}

/// Несколько живых кадров после смерти: акт исполняется планировщиком не сразу — `start()` и первый `update()` в разных кадрах ([`crate::logic::pol::sched`]).
fn kdr112_run_frames(scene: &mut GameScene, frames: usize) {
    use skin_ui::scene::SceneCtx;
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..frames {
        let _ = scene.tick(std::time::Duration::from_millis(50), &mut ctx);
    }
}

// Лента отношений: слушатель `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`, vtable
// `0x68FBE4`, слот 0), контракт с бинаря (idalib): писатель `sub_577D30(A,B,rel)` вызывает слот 0 с
// грузом `{A@+0, B@+12, rel@+24}` ({ДИЗ 0x577840}) ТОЛЬКО на изменившемся направлении (гейт `cur !=
// rel`, {ДИЗ 0x577DFD}, выше рассылки); слушатель `sub_510CB0` молчит при СЫРОМ имени `A ==
// "player"` ({ПСК 0x510CB0}): акт с игроком — ОДНА строка, без — ДВЕ; слово: `0 -> lgc_neutrals`,
// `1 -> lgc_enemies`, `2 -> lgc_friends` ({ДАН str_res.txt:181-183}); оба имени — display-имена
// таблицы ({ДИЗ 0x510d8c..0x510d93: `sub_576080` + `sub_576100`}, шаблон {ДИЗ 0x510da6
// `sub_5230E0`} + [0x510dd3 `sub_492000`], в ленту [0x510ddf `sub_56E350`]) — у порта
// [`crate::data::str_res::format2`] + [`GameScene::post_message`].

/// Golden-слово из ШИПНУТОГО `str_res.txt` — настоящим парсером порта по настоящим байтам.
fn kdr112_golden_word(key: &str) -> String {
    let bytes = crate::data::Assets::new(game_dir())
        .read_bytes("scripts/logic/str_res.txt")
        .expect("шипнутый str_res.txt читается из пака");
    crate::data::str_res::StringTable::parse("str_res.txt", &bytes)
        .expect("шипнутый str_res.txt разбирается")
        .resolve(key)
}

/// Golden-display-имя из ШИПНУТОГО `alignment.txt`: cp1251-байты колонки `name` декодируются тем же путём, что русские строки таблиц.
fn kdr112_golden_name(subteam: &str) -> String {
    let bytes = crate::data::Assets::new(game_dir())
        .read_bytes("scripts/logic/alignment.txt")
        .expect("шипнутый alignment.txt читается из пака");
    alignment::Alignment::parse(&bytes)
        .expect("шипнутый alignment.txt разбирается")
        .get(subteam)
        .unwrap_or_else(|| panic!("в alignment.txt нет строки {subteam}"))
        .name
        .clone()
}

/// Строки-отношения в ленте: шаблон «%s - %s - слово» узнаётся по хвостовому слову; чужие строки ленты («%s: обнаружен враг!!!», «В журнал добавлена запись») на него не похожи.
fn kdr112_relation_lines(messages: &[String]) -> Vec<&String> {
    messages
        .iter()
        .filter(|line| {
            ["враги", "нейтральное отношение", "союзники"]
                .iter()
                .any(|word| line.ends_with(word))
        })
        .collect()
}

// ПОЗА ЧЕРЕЗ ПЕРЕХОД: бег терялся (`Walk` вместо `Run`) при `Squad::form` → `Squad::land`:
// `SquadMember { person, label, items }` не нёс позы, тело собиралось заново с дефолтом
// конструктора `sub_545720` («шаг / стоя»). У оригинала терять нечего: `UsualLevelEnter` слот 1
// (`sub_5107C0`) тела не конструирует, переставляет.

/// Индекс единственного отрядного тела — фильтр `GameScene::squad_body_indices`.
fn squad_body(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            placement.team == squad::PLAYER_TEAM && placement.section == Section::People
        })
        .map(|(number, _)| number)
        .expect("h_house/china_town must carry exactly one player body")
}

// Регрессионные проверки на реальном корпусе для проводки, которой не видят чистые тесты `pick.rs`/`cursor_manager.rs`/`squad.rs` (события, реальная рамка камеры, реальная занятость).

fn key_event(code: KeyCode, pressed: bool) -> UiEvent {
    UiEvent::Key {
        code,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
        repeat: false,
    }
}

// Прицел и трассировка — пять проверок. Каждая гоняет НАСТОЯЩИЙ путь игры: карта грузится целиком, автобус ставится глаголом `spawnz` из очереди актов (как вступительная сцена), мышь двигается `UiEvent::CursorPosition`, выстрел начинается той же дверью, что клавиша и ИИ.

/// `h_house` с автобусом: `armored_vechicle` стоит в таблице расстановки с ПУСТОЙ фазой, то есть попадает на карту только скриптом. Вместимость `6`, сторона `enemy` (`Scripts/Logic/tech.txt`, `Scripts/Spawn/h_house.txt`): пассажиров дают из врагов той же стороны, иначе слот 3 (`sub_5804D0`) откажет.
/// ⛔ `None` — РОВНО одно: файлов игры нет. Остальное — паника с внятным текстом: стенд, тихо вернувший `None`, оставил бы проверки зелёными навсегда, ничего не измерив.
fn r6_h_house_with_a_bus() -> Option<(GameScene, usize)> {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "r6.act".to_owned(),
            b"strigger r6_bus = context(h_house,0) : spawnz(armored_vechicle).\n".to_vec(),
        )],
    ));
    // Единственный законный пропуск: файлов игры на этой машине нет.
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..12 {
        let mut ctx = silent_ctx(&sound, &text);
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
    let bus = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "armored_vechicle")
        .map(|(number, _)| number)
        .unwrap_or_else(|| {
            panic!(
                "СТЕНД НЕ СОБРАЛСЯ: за 12 кадров глагол `spawnz(armored_vechicle)` не поставил \
                     на h_house ни одного автобуса. Проверки прицела без носителя ничего не мерят. \
                     Смотреть: строка `armored_vechicle` в Scripts/Spawn/h_house.txt (фаза обязана \
                     быть ПУСТОЙ) и очередь актов (`strigger` с `context(h_house,0)`)"
            )
        });
    Some((scene, bus))
}

/// Люди стороны `enemy` — те, кого этот автобус согласится везти.
fn r6_enemy_people(scene: &GameScene) -> Vec<usize> {
    scene
        .entities()
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_ENEMY),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .collect()
}

/// Настоящее движение мыши: событие, а не запись в поле; гоняет кадровую цепочку курсора (`GameForm::updateCursor`) и отдаёт номер тела под курсором, если есть.
fn r6_move_mouse_and_pick(scene: &mut GameScene, at: (f64, f64)) -> Option<usize> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(UiEvent::CursorPosition { physical: at }, &mut ctx);
    let _ = scene.debug_cursor_over_pick(800, 600);
    match scene.cursor.pick {
        Some(Pick::Body { id, .. }) => Some(id as usize),
        _ => None,
    }
}

/// Навести камеру на тело и поставить курсор в середину кадра так, чтобы луч попал; `true` при попадании (в доме между камерой и фигурой может встать геометрия).
fn r6_aim_cursor_at(scene: &mut GameScene, body: usize) -> bool {
    let position = scene.body(body).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    r6_move_mouse_and_pick(scene, (400.0, 300.0)) == Some(body)
}

/// Пара «стрелок — цель», по которой выстрел проходит: линия чиста, ОД и патроны есть. Линию спрашивает ПРЯМО помощник — [`GameScene::ai_can_fire`] её не меряет (у фабрики `sub_5B71A0` такой двери нет); кандидатка широкая ([`Self::line_bodies_for_shot`], шаг 2 `sub_5B9540`).
fn r6_shooting_pair(scene: &GameScene, from: &[usize], at: &[usize]) -> Option<(usize, usize)> {
    from.iter().copied().find_map(|shooter| {
        at.iter()
            .copied()
            .find(|&target| {
                target != shooter
                    && scene.ai_can_fire(shooter, target)
                    && r6_line(scene, shooter, target).is_clear()
            })
            .map(|target| (shooter, target))
    })
}

/// Линия «глаза → глаза» с широкой кандидаткой — вопрос стендов с тех пор, как `ai_can_fire` перестал его понимать.
fn r6_line(scene: &GameScene, shooter: usize, target: usize) -> shot::LineOfFire {
    let (Some(from), Some(to)) = (scene.try_body(shooter), scene.try_body(target)) else {
        return shot::LineOfFire::Clear { distance: 0.0 };
    };
    let from_crouch = from.stance == movepoints::Stance::Crouch;
    let to_crouch = to.stance == movepoints::Stance::Crouch;
    let muzzle = Vec3::new(
        from.position[0],
        from.position[1],
        vision::eye_height(from.position[2], from_crouch),
    );
    let aim = Vec3::new(
        to.position[0],
        to.position[1],
        vision::eye_height(to.position[2], to_crouch),
    );
    shot::line_of_fire(
        muzzle,
        aim,
        Some(&scene.level.world_trace),
        &scene.line_bodies_for_shot(shooter, &[target]),
    )
}

/// Поставить `blocker` посреди отрезка «стрелок — цель» так, чтобы его цилиндр наведения ДЕЙСТВИТЕЛЬНО пересекал луч. Позицию помехи задаём руками, чтобы проверка была честной при любой позе: луч идёт на «уровне глаз» [`vision::eye_height`] (`z + 1.8` стоя, `z + 1.2` сидя — {ДИЗ sub_581870}),
/// цилиндр наведения ([`pick::BODY_PICK_HEIGHT`]) высотой `1.9` от СТУПНЕЙ. Раньше глаз был `z + 3.8` (перепутанные ветки `sub_581870`), и помеху приходилось поднимать на высоту луча; сейчас луч пересекает цилиндр и без подъёма, явная постановка задаёт ПОЗИЦИЮ, а не высоту глаза.
fn r6_block_the_line(scene: &mut GameScene, shooter: usize, target: usize, blocker: usize) {
    let (from, from_crouch) = {
        let body = scene.body(shooter);
        (body.position, body.stance == movepoints::Stance::Crouch)
    };
    let (to, to_crouch) = {
        let body = scene.body(target);
        (body.position, body.stance == movepoints::Stance::Crouch)
    };
    let ray_z =
        (vision::eye_height(from[2], from_crouch) + vision::eye_height(to[2], to_crouch)) * 0.5;
    scene.body_mut(blocker).position = [
        (from[0] + to[0]) * 0.5,
        (from[1] + to[1]) * 0.5,
        ray_z - pick::BODY_PICK_HEIGHT * 0.5,
    ];
}

/// Патроны в стволе стрелка — наблюдаемое «пуля вылетела»: [`GameScene::fire_one_bullet`] списывает ровно один патрон ПОСЛЕ ответа трассировки «линия чиста», при отказе — ничего.
fn r6_rounds_left(scene: &GameScene, body: usize) -> Option<i32> {
    GameScene::active_weapon_slot_of(scene.try_body(body)?, &scene.level.item_tables)
        .and_then(|(_slot, rounds)| rounds)
}

/// Полный магазин стрелку, чтобы «сколько осталось» было наблюдаемо (у тела расстановки счётчик патронов может быть не заведён).
fn r6_load_magazine(scene: &mut GameScene, body: usize, rounds: i32) -> bool {
    let Some(slot) = scene
        .try_body(body)
        .and_then(|placement| GameScene::active_weapon_slot_of(placement, &scene.level.item_tables))
        .map(|(slot, _)| slot)
    else {
        return false;
    };
    let Some(placement) = scene.try_body_mut(body) else {
        return false;
    };
    carried::set_rounds(&mut placement.inventory, slot, rounds)
}

// ПКМ в интерфейсе (потребители оригинала доказаны).

/// Правая кнопка, обе грани. Кадр 800×600, курсор логический — как [`Self::click_interface`].
fn right_mouse_event(pressed: bool) -> UiEvent {
    UiEvent::MouseButton {
        button: UiMouseButton::Right,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
    }
}

/// Скан холста за точкой, где HUD отвечает `HudHit::Widget(name)`. Хит-тест оригинала видит только ВИДИМЫЕ виджеты — скан по видимости: `weapon_icon` появляется лишь при непустых руках выделенного бойца.
fn find_widget_point(hud: &crate::level::hud::Hud, name: &str) -> Option<(i32, i32)> {
    let mut point = None;
    'scan: for y in (0..600).step_by(4) {
        for x in (0..800).step_by(4) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Widget(hit)) if hit == name)
            {
                point = Some((x, y));
                break 'scan;
            }
        }
    }
    point
}

/// Разложить HUD, как это делает клик (`GameScene::handle_hud_right_click`: `layout(800,600)` + `sync`): иначе скан шёл бы по неразложенному листу.
fn lay_out_hud_for_clicks(scene: &mut GameScene) {
    let state = scene.hud_state();
    if let Some(hud) = scene.ui.hud.as_mut() {
        hud.layout(800, 600);
        hud.sync(&state);
    }
}

// Туман войны: рендер-гейт незамеченных врагов.

/// Враг или своя сторона тела `index` (для фильтров тумана).
fn hostiles_of(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(index, _)| scene.is_hostile_to_player(*index))
        .map(|(index, _)| index)
        .collect()
}

/// Тело, которое отряд сейчас НЕ видит: проход зрения каждого своего тела, как у [`GameScene::observe_squad_sight`].
fn unseen_by_squad(scene: &GameScene, target: usize) -> bool {
    scene
        .bodies()
        .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
        .all(|(index, _)| {
            scene
                .visible_bodies_matching(index, |other| other == target)
                .is_none_or(|seen| !seen.contains(&target))
        })
}

// Внутриигровое меню (`M` / кнопка HUD 8 / хвост каскада `Esc`).

fn mouse_event(pressed: bool) -> UiEvent {
    UiEvent::MouseButton {
        button: UiMouseButton::Left,
        state: if pressed {
            UiElementState::Pressed
        } else {
            UiElementState::Released
        },
    }
}

/// Целый клик в точке логического холста интерфейса 800×600. Фиксирует размер кадра, чтобы физ→логическое преобразование [`GameScene::interface_point`] было тождественным.
fn click_interface(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) -> SceneCmd {
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(mouse_event(true), ctx);
    scene.on_event(mouse_event(false), ctx)
}

/// Экранные прямоугольники кнопок режима 1 из `OptionsScreen.txt` плюс смещение диалога `((800-471)/2, (600-420)/2) = (164, 90)`. Выписаны, а не спрашиваются у диалога: правка таблицы или центровки покажется падением, а не будет молча принята.
const BACK_BUTTON: (i32, i32) = (164 + 163, 90 + 397);

const EXIT_BUTTON: (i32, i32) = (164 + 311, 90 + 397);

/// `QuestionBox.txt`: лист `0,0,313,127` по центру `(243, 236)`, `yes` `40,99,95,123`, `no` `150,99,205,123`.
const YES_BUTTON: (i32, i32) = (243 + 67, 236 + 111);

const NO_BUTTON: (i32, i32) = (243 + 177, 236 + 111);

// F5: `B` — переключатель ИСТОЧНИКА активного предмета (`sub_56B780`), не клавиша инвентаря.

/// Контекст сцены, которым ключевые тесты гонят `on_event`.
fn silent_ctx<'a>(sound: &'a SilentPlayer, text: &'a TextRenderer) -> SceneCtx<'a> {
    SceneCtx {
        sound,
        text,
        present: None,
    }
}

/// Каждый занятый слот [`a_body_with_a_gappy_storage`] — вся группа `8`, кольцо или нет. Слот `1` (голова) В группе 8, поэтому слот рук не первый.
const GAPPY_OCCUPIED: [usize; 7] = [1, 3, 22, 24, 25, 26, 27];

/// Слоты, на которых `[`/`]` реально останавливаются: [`GAPPY_OCCUPIED`] без всего, что нельзя держать в руках (`sub_52D0E0` case 3: шлем `16`, ПАТРОНЫ `2` и ключ `128` исключены) и без самого слота рук `3` (четвёртое условие шага курсора, [`GameScene::fast_access_ring`]).
const GAPPY_RING: [usize; 3] = [24, 26, 27];

/// Выбранное тело игрока `h_house` с детерминированным хранилищем: шлем на голове, заряженный ствол в руках, рюкзак с патронами, ПУСТЫМ слотом, гранатой, ключом и аптечкой.
/// Слот `1` занят намеренно: без него наименьший занятый слот был слотом рук `3`, `iter_group(Group::Hands)` и `iter_group(Group::Everything)` давали одно и то же, и мутация, меняющая их местами, проходила весь набор; с предметом на голове ответы расходятся (`Some(3)` против `Some(1)`),
/// и «руки, и только руки» у [`GameScene::active_item_slot`] закреплено. Дыра на слоте `23` доказывает, что курсор пропускает пустые слоты, а не считает индексы.
/// ПАТРОНЫ на `22` и КЛЮЧ на `25` — жалоба владельца в виде стенда: занятые слоты группы `8`, которые кольцо должно перешагнуть (были остановками, пока не встал фильтр `sub_52D0E0`); `du` и `standart_medikit` — поставочные строки, оружие и аптечка разрешаются по настоящим таблицам.
/// ЩИТ на `27` — чтобы у кольца осталось ТРИ остановки после исключения слота рук ([`GameScene::fast_access_ring`]): с двумя `[` и `]` дают одну последовательность и проверки направления/заворота ничего не меряют.
fn a_body_with_a_gappy_storage(scene: &mut GameScene) -> usize {
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house names a player-team body");
    assert!(scene.debug_select_by_hex(anchor));
    let body = scene.selected().expect("the hex select must have taken");
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(28);
    // Слот 1 = единственный слот `Group::Head` и самый низкий слот группы 8.
    storage.place(1, carried::Carried::Armor("helmet".to_owned()));
    storage.place(
        3,
        carried::Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            // Меньше магазина `du`, чтобы у предиката перезарядки было что сказать.
            rounds: Some(2),
        },
    );
    storage.place(
        22,
        carried::Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(10),
        },
    );
    storage.place(24, carried::Carried::Grenade("handy_grenade".to_owned()));
    storage.place(25, carried::Carried::Key("old_key".to_owned()));
    storage.place(
        26,
        carried::Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(3),
        },
    );
    storage.place(27, carried::Carried::Shield("shield".to_owned()));
    let occupied: Vec<usize> = storage
        .iter_group(crate::logic::death::Group::Everything)
        .map(|(slot, _item)| slot)
        .collect();
    assert_eq!(
        occupied, GAPPY_OCCUPIED,
        "the fixture is what the ring tests assume"
    );
    scene.body_mut(body).inventory = storage;
    scene.body_mut(body).fast_access = false;
    scene.body_mut(body).fast_access_slot = None;
    body
}

/// Каждый слот тела, чей предмет РИСУЕТСЯ в руке, с видом, которым он рисуется. Карта уровня ([`LevelData::prop_kinds`]) ключуется моделью, а «в каком слоте что» тесты считают здесь — прямо из инвентаря, как игра (раньше ключом был слот, и переложенный предмет из карты выпадал).
fn prop_slots(scene: &GameScene, body: usize) -> Vec<(usize, usize)> {
    scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .filter_map(|(slot, item)| Some((slot, scene.prop_kind_of(item)?)))
        .collect()
}

// `path_grid` (слой 0 оверлея гексов). ⚠️ Каждый тест ниже гоняет САМУ МЫШЬ через `on_event`, а не внутренний построитель маршрута: дважды полный `cargo test --lib` зеленел над правкой, потому что ФОРМУЛА была покрыта, а ПУТЬ К НЕЙ — нет.

/// Экранные точки кадра 800×600 на `h_house`, трассируемые в гекс, ДОСТИЖИМЫЙ для выделенного бойца. Записаны, а не пересчитываются: проверка, переставшая что-либо накрывать, обязана УПАСТЬ, а не молча крутить пустой цикл.
/// Снимает [`sweep_h_house_hex_points`] (`--ignored`, печатает строки для вставки; четвёрку отбирает «самой дальней точкой», гексы обязаны быть разными). Переснимать, когда сдвинулась камера захода или расстановка (камера наводится на выделенного бойца, он садится в клетку зоны `player` по жребию):
/// это не поломка проверок, они и должны падать, когда вид уехал.
const H_HOUSE_HEX_POINTS: [((i32, i32), usize); 4] = [
    ((380, 220), 1787),
    ((80, 560), 939),
    ((600, 60), 2862),
    // Переснято свипом (процедура `sweep_h_house_hex_points`): точка (120,240) после правки трассера «проскок навесов» ложится на соседний 1249, свип вернул тот же гекс 1248 свежей координатой.
    ((160, 360), 1248),
];

/// Одно физическое движение мыши, как его сообщает окно.
fn move_mouse(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (x as f64, y as f64),
        },
        ctx,
    );
    // КАДР после движения: `GameForm::updateCursor` (`0x570DA0`), порт гонит его из `Self::interface_overlay` раз за кадр, он обновляет пикинг и менеджер курсора кадра. Headless-тест кадра не имеет, это его замена — собственный вызов сцены, не переписанная копия; без него клик действовал бы на менеджер, который никто не считал.
    scene.refresh_cursor_manager(800, 600);
}

/// `h_house` в кадре 800×600 с мышью по событиям — состояние уровня, когда игрок двигает мышь над ним. Уровень уже входит с выбранным единственным бойцом, выбирать руками нечего.
/// Кампания заменяется пустой ([`quiet_after_load`]): вступительная катсцена держит очередь актов, а под ней клик до карты не доходит.
fn h_house_with_a_mouse() -> Option<GameScene> {
    let mut scene = real_h_house();
    quiet_after_load();
    scene.input.frame_size = (800, 600);
    Some(scene)
}

/// Тело игрока и поставочный РОБОТ на одной карте; `None`, если на уровне роботов нет (на 8 из 32 поставочных).
fn a_hacker_and_a_robot(scene: &GameScene) -> Option<(usize, usize)> {
    let hacker = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.movement.is_some()
        })
        .map(|(number, _)| number)?;
    let robot = scene
        .bodies()
        .find(|(_, placement)| {
            placement.is_robot
            && turn::side_of_team(&placement.team) != Some(turn::Side::Player)
            // Без хода к цели взламываются только односкетные роботы (`hack::needs_approach`): цепочку подхода порт отвергает.
            && placement.footprint_rings == 0
        })
        .map(|(number, _)| number)?;
    Some((hacker, robot))
}

/// Поставить бойца ВПЛОТНУЮ к цели — в клетку, до которой его довёл бы подход ([`GameScene::start_hack_approach`]). Нужно проверкам самого взлома: далёкая цель означает не отказ, а ходьбу ([`crate::logic::hack::needs_approach`]), а они про бросок, очки и стороны; ходьбу проверяет `a_far_robot_is_walked_up_to_before_the_roll`.
fn stand_next_to(scene: &mut GameScene, actor: usize, target: usize) {
    let actor_hex = scene.body(actor).hex;
    let goal = scene
        .blocker_toward(actor_hex, target)
        .expect("волна обязана достать шипнутого робота")
        .from;
    scene.body_mut(actor).hex = goal;
}

// Какой вход вскрывает контейнер: hack-клик обслуживает ТОЛЬКО сущности ({ДИЗ 0x562040}: нет сущности под курсором → gf_no_ent_4_hack «Нельзя взломать»), контейнер вскрывается ОБЫЧНЫМ использованием ({ДИЗ 0x5663A0}: сначала объект под курсором `vtable+8`, потом сущность `vtable+4`).

/// Уличная клетка ВПЛОТНУЮ к гексу банкомата (проверки «вплотную» `sub_566F50`). Замер по поставочной карте: гекс банкомата (2744) заперт со всех шести рёбер («киоск»), сосед 2651 доступен с улицы (волна от 2652 достигает его за 1 шаг).
const ATM_ADJACENT_HEX: usize = 2651;

/// Хакер игрока ВПЛОТНУЮ к банкомату `BMachine` china_town (не НА его гексе: заперт со всех сторон, [`ATM_ADJACENT_HEX`]); мудрость выставляет вызывающий.
fn a_player_hacker_at_the_atm(scene: &mut GameScene, wisdom: i32) -> usize {
    let hacker = scene.debug_spawn_at("stormtrooper_2", ATM_ADJACENT_HEX);
    assert_ne!(hacker, 0, "актёр заспавнился");
    assert!(scene.debug_set_body_team(hacker, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hacker), "свой боец выбирается");
    assert!(scene.debug_set_wisdom(hacker, wisdom));
    hacker
}

// Подход к контейнеру и окно содержимого: клик «использовать» строит ходьбу слотом 1 `ObjectUseManager` (`sub_568640`: волна по клеткам объекта, путь, `MoveActivity 0x8FBB`), вскрытие — слотом 2 (`sub_567E20`) ПО ПРИБЫТИИ;
// успех открывает окно-хранилище (`sub_5729A0`: тот же лист персонажа с полкой `StoreBoxGround2` вместо пола), пол содержимое НЕ получает. Раньше клик вскрывал банкомат с любого расстояния (n.log:429) и высыпал набор на пол.

/// Фракции, которым строка `player` таблицы выравниваний объявляет вражду ({ДАН} `Scripts/Logic/alignment.txt:1`): патруль у банкомата рвёт подход (n.log:434-436), в проверках подхода они нейтральны.
const PLAYER_HOSTILE_FACTIONS: [&str; 5] =
    ["police", "mercenaries", "army", "s_service", "crusader"];

fn neutralize_player_hostiles(scene: &mut GameScene) {
    for faction in PLAYER_HOSTILE_FACTIONS {
        scene.debug_set_relation(
            alignment::PLAYER_FACTION,
            faction,
            alignment::Relation::Neutral,
        );
    }
}

/// Клетка в 12..=30 шагах волной от `from` — далёкая, но достижимая. В маленькой замкнутой комнате (сейф) максимум меньше 12 — берётся самая дальняя: важна сама ходьба, не длина.
fn a_far_reachable_hex(scene: &GameScene, from: usize) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("карта несёт сетку");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(sealed, from, occupant_lookup(&occupancy));
    let max_distance = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex))
        .max()
        .expect("от стартовой клетки карта достижима");
    let target = max_distance.min(30);
    (0..sealed.hexes.len())
        .find(|&hex| field.distance(hex) == Some(target))
        .expect("клетку максимальной дистанции волна обязана дать")
}

/// Уличная клетка ВПЛОТНУЮ к объекту: первый сосед первой его клетки — туда подход и приводит бойца (цель волны с нулевой дистанцией, маршрут пуст). Ходьбу меряют `a_far_container_is_walked_up_to_before_it_opens` и сценарий kdr85.
fn a_hex_beside(scene: &GameScene, cells: &[(usize, usize)]) -> usize {
    let sealed = scene.world.sealed_grid.as_ref().expect("карта несёт сетку");
    for &(x, y) in cells {
        for direction in 0..6 {
            if let Some((nx, ny)) = hex::neighbour(x, y, direction) {
                if let Some(candidate) = sealed.index(nx, ny) {
                    return candidate;
                }
            }
        }
    }
    panic!("у объекта {cells:?} нет ни одной соседней клетки в сетке");
}

/// Кадры крутятся, пока держится отложенное использование.
fn run_out_pending_object_use(scene: &mut GameScene) {
    let tick = Duration::from_millis(16);
    for _ in 0..8_000 {
        if scene.debug_pending_object_use().is_none() {
            return;
        }
        scene.debug_advance_movement(tick);
    }
    panic!("подход к контейнеру не завершился за 8000 кадров");
}

/// Ставит тело на настоящий достижимый длинный маршрут и запускает ходьбу СОБСТВЕННЫМ путём click-to-move; `Some(index)`, когда ходьба идёт. Маршрут берётся с `Self::sealed_grid` — той таблицы, что читает `start_move_to_cursor` (`tests/logic_movement.rs`).
/// ⚠️ Поставочная кампания заменяется пустой: вступительная сцена `h_house` (`__sys.act:449`, `first_scene_act`) содержит три `run(...)` на первых кадрах и двигает СВОИ тела, добавляя камере посторонние цели; тесту нужна тишина вокруг одной ходьбы (ходьбы пер-тельные, чужой слот скриптовый `run` не отбирает).
fn start_a_long_watched_walk(scene: &mut GameScene) -> Option<usize> {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
    let sealed = scene.world.sealed_grid.clone()?;
    let (index, start_hex) = scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.movement.is_some()
                && placement.walk_speed.is_some()
                && turn::side_of_team(&placement.team).is_some()
        })
        .map(|(index, placement)| (index, placement.hex))?;
    let field = crate::logic::path::PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)?;
    if target_hex == start_hex {
        return None;
    }
    // Все MOVE-галочки включены: ход этого тела игрок должен СМОТРЕТЬ — единственный случай, где `sub_52AB50` строит `EntityTake`.
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(ALL_MOVES_SHOWN);
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    scene.is_moving().then_some(index)
}

// Три обхода реестра маской `0x0A` — «кем игрок не командует».

/// Чья подкоманда на `h_house` вообще есть — общий хвост трёх проверок ниже.
fn a_subteam_of(scene: &GameScene) -> (usize, String) {
    scene
        .bodies()
        .find(|(_, placement)| !placement.subteam.is_empty())
        .map(|(number, placement)| (number, placement.subteam.clone()))
        .expect("на h_house должна найтись запись с непустой подкомандой")
}

/// Отвести все тела, кроме двух рабочих, от сцены броска: `throw_is_safe` читает ТОЛЬКО позиции, слова записей и подкоманды, телепорт ничему другому не мешает.
fn clear_the_stage(scene: &mut GameScene, keep: &[usize]) {
    let numbers: Vec<usize> = scene.bodies().map(|(number, _)| number).collect();
    for number in numbers {
        if !keep.contains(&number) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "номер записи в позиции-заглушке: точность не играет роли"
            )]
            let x = -500.0 - number as f32;
            scene.body_mut(number).position = [x, 0.0, 0.0];
        }
    }
}

// Швы штурмового листа на поставочных данных.

/// Поставочный уровень, на котором проверяется штурм: `prison` несёт десять `assault`-размещений (`Scripts/Spawn/prison.txt`, метки `p_a`/`a_a`/… против `ai.txt`), `h_house` — ни одного.
const ASSAULT_LEVEL: &str = "prison";

// Боты, автобус и паникёр на поставочных данных.

/// Поставочный уровень для БОТ-половины: `china_town` несёт `a_bot` и `t_bot` на фазе 0, `h_house` — ни одного из пяти гражданских классов.
/// ⚠️ АВТОБУС на загрузке уровня не проверить ни на одной карте: {ДАН} `bus(...)` — поведение ровно двух меток `ai.txt` (`china_train1`, `china_train2`), и все 15 строк корпуса с ними (шесть `city_bus_02*` china_town, три gigamarket, шесть `city_bus_01*` police_dept) несут ПУСТУЮ ячейку `phase` — это `spawnz` (`_bus_turn.act`), загрузка их не ставит (`load_population`).
/// Классификация утверждается по телам ниже; половина «существует хоть одно такое тело» вернётся вместе с `PoL::SpawnAct`.
const CIVIL_LEVEL: &str = "china_town";

// Гранатная ветка thinkAttack штурмовика (`5A5B10:375-381`).

/// Расстановка «куча игроков» на `h_house`: штурмовик-полицейский с гранатой в подсумке против двух тел на стороне ИГРОКА (4). Дефект `sub_5B5E50` (любое 2/8-тело у точки запрещает бросок) делает живой бросок возможным только по стороне 4,
/// а `is_enemy("police", "player")` делает их законными целями боевого фильтра `sub_5B4950`. Дистанция 5.2 — за самозапретом 1.2×4.0 и внутри обзора.
fn seat_assault_grenadier(scene: &mut GameScene) -> (usize, usize, usize) {
    let police: Vec<usize> = scene
        .body_numbers()
        .filter(|&n| {
            scene.body(n).subteam == "police"
                && scene.body(n).health.is_some()
                && !scene.body(n).is_vehicle
        })
        .collect();
    assert!(
        police.len() >= 3,
        "h_house must seat three police-subteam people, or the cluster is fiction"
    );
    let (assault, victim, witness) = (police[0], police[1], police[2]);
    // Штурмовой класс, ствол в руки, граната в рюкзак; активный предмет = РУКИ (быстрый доступ ряда (~a b) сажает курсор на второе оружие кольца).
    scene.body_mut(assault).behaviour = ai_table::Behaviour::Assault;
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(assault).inventory.slot_count())
        .start;
    scene.body_mut(assault).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: Some(30),
        },
    );
    let _ = scene.body_mut(assault).inventory.insert(
        crate::logic::death::Group::Backpack,
        carried::Carried::Grenade("handy_grenade".to_owned()),
    );
    scene.body_mut(assault).fast_access = false;
    scene.body_mut(assault).fast_access_slot = None;
    scene.body_mut(assault).current_mp = Some(500);
    scene.body_mut(assault).health = Some(health::Health::full(100_000));
    // Цели — сторона игрока: цели боевого фильтра и не запрет для `sub_5B5E50`. Остальные живые тела — туда же: дефект обходит ВСЕ тела 2/8 у точки, чужой прохожий из соседней комнаты запретил бы бросок.
    let others: Vec<usize> = scene.body_numbers().filter(|&n| n != assault).collect();
    for n in others {
        scene
            .world
            .entities
            .set_team(n, registry::TEAM_PLAYER_SQUAD);
    }
    scene.debug_teleport_body_beside(victim, assault);
    scene.debug_teleport_body_beside(witness, victim);
    // Куча в 5.2 юнитах: жертва с жертвой вплотную (внутри разлёта), метатель за самозапретом 1.2×radius; лицом к куче, чтобы обзор их видел.
    let at = scene.body(assault).position;
    scene.body_mut(victim).position = [at[0] + 5.2, at[1], at[2]];
    scene.body_mut(witness).position = [at[0] + 5.7, at[1], at[2]];
    scene.body_mut(assault).facing_degrees = 90.0;
    (assault, victim, witness)
}

// Отладочные читы оконного режима. Клавиши жмутся СОБЫТИЯМИ (тот же ввод, что у окна); швы зовутся напрямую только там, где меряется счётчик.

/// Пуля, отнимающая ровно `lost` ОЗ — вход god-зажима [`GameScene::apply_bullet_arrival`] (у реальной пули урон собирают слоты блока).
fn cheat_bullet(target: usize, lost: i32) -> shoot_activity::PendingHit {
    use crate::logic::damage::{BlockOutcome, SlotOutcome};
    use crate::logic::items::DamageType;
    shoot_activity::PendingHit {
        arrive_at: 0.0,
        target: Some(target),
        // Точка прилёта у попадающей пули не читается: тело съедает пулю раньше.
        point: [0.0; 3],
        outcome: attack::BulletResolved {
            roll: None,
            accuracy_percent: 100,
            distance: 0.0,
            hit: true,
            zone: None,
            damage: Some(BlockOutcome {
                slots: [
                    SlotOutcome {
                        damage_type: DamageType::Strike,
                        base: lost,
                        scaled: lost,
                        outcome: crate::logic::damage::DamageOutcome::Health(lost),
                        counted: lost,
                    },
                    SlotOutcome {
                        damage_type: DamageType::None,
                        base: 0,
                        scaled: 0,
                        outcome: crate::logic::damage::DamageOutcome::Health(0),
                        counted: 0,
                    },
                    SlotOutcome {
                        damage_type: DamageType::None,
                        base: 0,
                        scaled: 0,
                        outcome: crate::logic::damage::DamageOutcome::Health(0),
                        counted: 0,
                    },
                ],
                health_lost: lost,
                total: lost,
            }),
            reaction: None,
        },
    }
}

// Вторая половина: НАСТОЯЩИЙ путь лута с земли — use-клик по ТРУПУ. Клик наполняет `EntityUseManager` (`sub_569380` → `sub_56AE20`), боец подходит слотом 1 (`sub_5683A0`, `MakeMoveActivity 0x8FBB`), по прибытии слот 6 (`sub_56FD70`) зовёт `Accept`,
// визитор `sub_572110` открывает окно `sub_550E90`: полка земли `UsualGround` вокруг ЦЕЛИ (subject формы `sub_587FB0` `this+16`), радиус полки 2.0 (`sub_569660`, `0x40000000`; 5.0 из `sub_572110` — радиус `RadiusHeroScroller`, не полки).
// В бою визитор отказывает (`gf_cant_trade`). Деньги из полки — в кошелёк (`sub_52C360`), вещи — на курсор.

/// Жертва с деньгами в рюкзаке на соседней клетке умирает по-настоящему (`debug_kill_body` → `retire_dead_body` → `die_over_hex`): лут рассыпается ±0.45 вокруг гекса смерти («убил Лора — деньги на земле»), раскладки дропа руками нет. Возвращает `(номер жертвы, гекс смерти)`.
/// Сосед ДОСТИЖИМ с клетки бойца (дистанция волны 1): первые по индексам соседи уличных клеток бывают «киосками» (2745) — заперты со всех шести рёбер, волна не выходит.
fn a_dead_victim_with_money_beside(scene: &mut GameScene, killer_hex: usize) -> (usize, usize) {
    let sealed = scene
        .world
        .sealed_grid
        .as_ref()
        .expect("china_town несёт сетку")
        .clone();
    let (x, y) = sealed.coords(killer_hex).expect("боец в сетке");
    let occupancy = scene.occupancy_by_hex();
    let field = PassField::compute(&sealed, killer_hex, occupant_lookup(&occupancy));
    let victim_hex = (0..6)
        .filter_map(|d| hex::neighbour(x, y, d).and_then(|(nx, ny)| sealed.index(nx, ny)))
        .find(|&candidate| field.distance(candidate) == Some(1))
        .expect("у клетки бойца есть достижимый сосед в сетке");
    let victim = scene.debug_spawn_at("stormtrooper_2", victim_hex);
    assert_ne!(victim, 0, "жертва заспавнилась");
    assert!(
        scene.debug_put_in_backpack(victim, crate::logic::carried::Carried::Money(Some(500)),),
        "деньги легли в рюкзак жертвы"
    );
    scene.debug_kill_body(victim, None);
    (victim, victim_hex)
}

// Посадка и езда игроком. Данные: `china_town` ставит `jeep` (`team = none`, tech.txt: mp 54, capacity 4, dexterity 40 → цена шага 3, drive 35, size large) и шестёрку `city_bus_02*` (team enemy, mp 60, dex 40, drive 800).

/// `china_town` с БЕЗДЕЙСТВЕННОЙ кампанией (акты карты держали бы гейт хода) — для посадки и езды; приём `tests/logic_carrier_wiring.rs`: рантайм ставится ДО загрузки.
fn china_town_for_vehicles() -> Option<GameScene> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
    pin_level_rng("china_town");
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(assets, "china_town")
        .unwrap_or_else(|error| panic!("china_town must load: {error}"));
    crate::logic::squad::roster::reset();
    Some(scene)
}

/// `jeep` из расстановки china_town — ничья машина (side 1) с capacity 4.
fn the_jeep(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "jeep")
        .map(|(number, _)| number)
        .expect("china_town ставит jeep при загрузке (фаза 0)")
}

/// Боец отряда с механикой: `moru` стоит в стартовой расстановке china_town, его `mechanics = 45` проходит порог jeep (`drive 35`). В отряд переводится швом [`GameScene::debug_set_body_team`] (как `a_player_hacker_at_the_atm`), затем телепортируется на поданный гекс.
fn a_player_mechanic(scene: &mut GameScene, hex: usize) -> usize {
    let moru = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "moru")
        .map(|(number, _)| number)
        .expect("china_town ставит moru при загрузке (фаза 0.1.2.3)");
    assert!(scene.debug_set_body_team(moru, registry::TEAM_PLAYER_SQUAD));
    assert!(scene.debug_teleport_body(moru, hex));
    assert!(scene.debug_select(moru), "свой боец выбирается");
    moru
}

/// Первый свободный гекс из ОБЛОЧКИ габарита носителя ([`carrier::drop_cells`]) — где игрок встал бы, чтобы сесть.
fn a_free_cell_beside(scene: &GameScene, carrier: usize, step_back: usize) -> usize {
    let placement = scene.body(carrier);
    let grid = scene
        .world
        .sealed_grid
        .as_ref()
        .expect("china_town ships a grid");
    let occupied: Vec<bool> = (0..grid.hexes.len())
        .map(|hex| scene.debug_occupant_of_hex(hex).is_some())
        .collect();
    let mut cells = carrier::drop_cells(grid, &occupied, placement.hex, placement.footprint_rings);
    assert!(!cells.is_empty(), "вокруг jeep есть свободные клетки");
    cells.remove(step_back.min(cells.len() - 1))
}

fn tick_china_town(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for _ in 0..frames {
        scene.tick(std::time::Duration::from_millis(16), &mut ctx);
    }
}

// Живые события мыши (общие для тестов приказов и группы): дрожь между нажатием и отпусканием обязательна.

/// Физическая точка кадра, в которую камера проецирует `world`.
fn screen_of(scene: &GameScene, world: Vec3) -> (i32, i32) {
    let (width, height) = scene.input.frame_size;
    let clip = scene
        .rig
        .camera
        .view_projection_matrix(width as f32 / height as f32)
        * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (
        ((ndc.x + 1.0) * 0.5 * width as f32) as i32,
        ((1.0 - ndc.y) * 0.5 * height as f32) as i32,
    )
}

/// Движение мыши событием окна и кадр после него (`GameForm::updateCursor`).
fn live_move(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (f64::from(x), f64::from(y)),
        },
        ctx,
    );
    let (width, height) = scene.ui_canvas_i32();
    scene.refresh_cursor_manager(width, height);
}

/// Целый щелчок ЛКМ событиями окна: навести, нажать, дрогнуть на пиксель, отпустить, вернуться.
fn live_click(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    live_move(scene, ctx, x, y);
    scene.on_event(mouse_event(true), ctx);
    live_move(scene, ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), ctx);
    live_move(scene, ctx, x, y);
}

/// Точка панели бойца `body` в отряде (`HudHit::Monitor`).
fn monitor_point_of(scene: &mut GameScene, body: usize) -> (i32, i32) {
    let (width, height) = scene.input.frame_size;
    let (width, height) = (width as i32, height as i32);
    let state = scene.hud_state();
    let panel = state
        .monitors
        .iter()
        .position(|row| row.body == body)
        .expect("у бойца есть панель отряда");
    let hud = scene.ui.hud.as_mut().expect("HUD h_house");
    hud.layout(width, height);
    hud.sync(&state);
    for y in (0..height).step_by(4) {
        for x in (0..width).step_by(4) {
            if matches!(hud.hit_test(x, y), Some(crate::level::hud::HudHit::Monitor(index)) if index == panel)
            {
                return (x, y);
            }
        }
    }
    panic!("панель {panel} не находится на экране");
}
