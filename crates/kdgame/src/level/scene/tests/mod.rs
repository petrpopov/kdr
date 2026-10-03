//! Тесты сцены: разложены по областям, общие помощники — здесь.

use super::*;
use crate::level::basis::BasisVertex;
use crate::level::document::{EffectPlacement, ObjectPlacement};
use crate::level::gpu::StageSource;
use crate::level::shader::{BlendFactor, BlendMode};
use crate::logic::grid::{Hex, HexProperty};
use crate::logic::pol::world::ScriptWorld;
use crate::logic::registry::{
    ANY_PLACE, KIND_PEOPLE, KIND_VEHICLE, PLACE_ON_MAP, TEAM_PLAYER_SQUAD,
};
use skin_ui::audio::SilentPlayer;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use vis::algebra::{Matrix3, Point2, Point3, Quaternion, Vector3};
use vis_mesh::mesh::{Mesh, MeshNode, RawPiece};
use vis_mesh::RenderPiece;

mod ai;
mod bodies;
mod camera;
mod death;
mod grid_overlay;
mod input;
mod items_and_stance;
mod level_exit;
mod loading;
mod misc;
mod movement;
mod selection_and_vision;
mod shots;
mod throw_and_destruction;
mod turns;
mod ui_menus_journal;
mod ui_screens;
mod world;

fn identity() -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

/// Real-corpus gate for the M3 "only the map change" wiring
/// (`GameScene::go_through_exit`/`on_event`'s digit-key handling). The decision logic itself
/// (`resolve_exit`) has its own exhaustive corpus gate in `tests/logic_transitions.rs`; this
/// only has to prove the scene glue actually calls it and acts on the answer.
const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// [`real_h_house`], generalized to any shipped level name -- M5.4's own tests use this for
/// `prison` (multi-member squad) alongside the pre-existing `h_house` corpus gates.
/// Закрепляет зерно генератора на текущем потоке ДО загрузки.
///
/// Живая игра сеет генератор часами, как движок (`crate::logic::rng`'s module doc), и потому
/// расставляет тела каждый запуск по-новому. Проверке, которая говорит «боец стоит в клетке
/// N», нужна ОДНА раскладка, и вот она. Число само по себе ничего не значит — важно лишь,
/// что оно не меняется; [`level_population_seed`] взят затем, чтобы раскладка совпала с той,
/// на которой эти проверки писались.
fn pin_level_rng(name: &str) {
    crate::logic::rng::pin_seed(Some(level_population_seed(name)));
}

fn real_level(name: &str) -> Option<GameScene> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    pin_level_rng(name);
    let assets = Rc::new(Assets::new(base));
    Some(GameScene::load(assets, name).unwrap_or_else(|error| panic!("{name} must load: {error}")))
}

fn real_h_house() -> Option<GameScene> {
    real_level("h_house")
}

/// Кампания БЕЗ триггеров — для проверок механики кольца и паузы.
///
/// Гейт хода (`sub_510260`) держит кольцо, пока очередь актов непуста, а на шипнутых картах
/// вступительные триггеры кампании её ДЕРЖАТ: `first_scene_act` на h_house (~26 с) и
/// `pol_bus_01_spawn` на police_dept (катсцена трамвая с репликой, ждущей игрока). Проверка,
/// которая меряет кольцо или паузу меню, с живой кампанией мерила бы катсцену, а не свой
/// предмет; шов [`crate::logic::pol::runtime::install`] (заведён для интеграционных
/// проверок) ставит потоку рантайм без единого триггера — очередь пуста всегда, гейт
/// открыт, кольцо тикает каждый кадр. Живую связку «гейт + настоящая кампания» меряет
/// [`a_busy_campaign_queue_holds_the_turn_ring_and_releases_it_when_the_scene_ends`].
fn install_triggerless_campaign() {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
}

/// helper: select the first body whose `people.txt` `wisdom` is above zero, and answer
/// what it is. Three shipped rows really do carry `wisdom 0` and, by `sub_566F50`'s
/// `cmp eax, esi; jle` (strictly greater), such a body cannot open even a threshold-`0` door —
/// so a use test must not draw one by accident.
fn select_a_body_with_wisdom(scene: &mut GameScene) -> i32 {
    let Some((index, wisdom)) = scene
        .bodies()
        .map(|(index, placement)| (index, placement.wisdom))
        .find(|(_, wisdom)| *wisdom > 0)
    else {
        return 0;
    };
    scene.selected = Some(index);
    wisdom
}

// Переход между картами по КОНЦУ ХОДА — живой дефект 2026-08-16: «бойца переводишь на точки
// перехода и отдаёшь ход, а вместо смены карты продолжается ход AI».
//
// Диагноз в числах, снятый ЭТИМИ тестами до правки: боец доходит до гекса `783`, его `Joint`
// равен `0x1`, `shared_joint_mask` по всему отряду даёт `0x1`, `resolve_exit(h_house, 1)` —
// `Arrives{china_town}`. То есть условие достигалось ПОЛНОСТЬЮ, а `go_through_exit` за весь
// прогон не звался ни разу: его единственным вызывающим был `Shift`+цифра — приём самого порта,
// а не конец хода. Гипотезы «условие не достигается» и «гейт боя гасит молча» отпали замером, а
// не рассуждением: маска ненулевая, а никакого гейта на пути и не было.

/// Ведёт отряд h_house (ровно одно тело, `tests/logic_squad.rs`) на ближайший достижимый гекс
/// стыка ТЕМ ЖЕ путём, что игрок: выделить, назначить цель, дать ходьбе доиграть. Возвращает
/// гекс, на котором боец встал, и его маску `Joint`.
///
/// Бой снимается принудительно ([`GameScene::debug_pin_combat_mode`]): вне боя очки движения не
/// списываются вовсе (`logic::movement`'s own module doc), так что маршрут через полкарты
/// доигрывает целиком и тест не зависит от того, кого именно видит боец на старте.
fn walk_the_party_onto_a_crossing(scene: &mut GameScene) -> Option<(usize, u32)> {
    let grid = scene.grid.clone()?;
    let sealed = scene.sealed_grid.clone()?;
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
    // 16 ms frames, generously capped: h_house is 68×63 and the walk can cross most of it.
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

// -- `N2.5`: четыре прохода `sub_566740` -------------------------------------------------

/// Первая техника карты, которую можно записать в отряд, — на `h_house` это `patrol_drone`.
fn a_vehicle_of(scene: &GameScene) -> Option<usize> {
    scene
        .entities
        .walk(
            registry::KIND_VEHICLE,
            registry::ANY_TEAM,
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
}

// -- `R9`: досрочные возвраты sub_5C39D0/sub_5C3AE0 --------------------------------------

/// Первый боец отряда — у него САМЫЙ МАЛЫНЬКИЙ номер слота на карте: реестр уровня сажает
/// отряд первым, население после (док `load_population`, `[ДИЗ 0x5107C0]`).
fn a_squad_body_of(scene: &GameScene) -> usize {
    scene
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

// ==================== убитые не воскресают ====================
//
// Четыре проверки того самого дефекта, который видел владелец: убил торговца на `china_town`,
// ушёл на `h_house`, вернулся — торговец стоял живым. Путь каждого — НАСТОЯЩИЙ: карта грузится
// целиком, переход — [`GameScene::arrive_at_named_level`], смерть — [`Self::debug_kill_body`],
// то есть путь выстрела и взрыва минус прицеливание, и оповещение `3` доходит до
// [`Self::respawner_hears_a_death`], как и до кампании.
//
// ⛔ Шапка обязательна: синглтоны (`campaign`, `pol::runtime`, `kills`) живут на потоке теста,
// но состав испытуемого запуска обязан быть явным, как в `r6_h_house_with_a_bus`.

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

// ==================== смерть члена фракции и отношения к игроку ====================
//
// Разведка: `docs/superpowers/specs/2026-09-07-kdr112-faction-kill-relations.md` и
// `recon/annotations/kdgame-kdr112.jsonl`. Коротко: в движке 1.64 отношения пишет РОВНО ОДИН
// писатель (`sub_577D30`), и зовёт его только скриптовый акт `alignment()` (`sub_631CD0`);
// реакция кампании на убийства — поимённая (`kill_lor` → bar_guard, `kill_deny` → синдикат +
// bar_guard), не по фракции. Проверки ниже гоняют НАСТОЯЩУЮ кампанию (шипнутые акты),
// НАСТОЯЩУЮ карту freezone и НАСТОЯЩУЮ смерть — дверь [`Self::debug_kill_body`], как у KDR-44.

fn kdr112_reset() {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::kills::reset_for_tests();
}

/// Свободная зона с приехавшим отрядом. Отряд берётся с `h_sandbox` (там есть строка
/// `team = player`), а не с `h_house`, и вот почему: вход на `h_house` взводит
/// `start_game` (`__sys.act:44`) — интро-сцену со штурмом, чьи `say` ждут закрытия
/// диалога игроком. Это ДОЛГИЙ акт в голове ГЛОБАЛЬНОЙ очереди (очередь переживает
/// смену карты), а планировщик (`crate::logic::pol::sched`) пускает ТОЛЬКО голову:
/// пока интро не доиграло, никакой `alignment` за ним не исполнится — в headless-прогоне
/// диалог некем закрыть. В живой игре к свободной зоне интро давно закончено.
fn kdr112_reach_freezone() -> Option<GameScene> {
    kdr112_reset();
    let mut house = real_level("h_sandbox")?;
    assert!(
        !house.squad().is_empty(),
        "СТЕНД НЕ СОБРАЛСЯ: h_sandbox обязан дать отряд из своей строки team=player"
    );
    let Some(mut freezone) = house.arrive_at_named_level("freezone", None) else {
        panic!("freezone must load as a named-level destination");
    };
    // Выхода h_sandbox→freezone в levels.txt нет — прилёт без точки пересечения; важно,
    // что отряд при этом сел (строк team=player в freezone.txt нет, так что единственный
    // «player» на карте — приехавший).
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
        let idle = crate::logic::pol::runtime::with(&scene.assets, |rt| rt.queue().is_empty());
        if idle {
            return;
        }
        let _ = scene.tick(std::time::Duration::from_millis(50), &mut ctx);
    }
    panic!("очередь актов не опустела за {max_frames} кадров -- долгая сцена не доиграла");
}

/// Единственное тело с этим `sys_name` — и Lor на freezone один
/// (`Spawn/freezone.txt`, `quantity 1`).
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

/// Любое тело ЧУЖОЙ стороны — стрелять в Лора будет солдат синдиката.
/// Убийца-чужой БЕЗ фракции (дрон: `ai.txt` не даёт машинам подкоманды) — движку
/// `sub_575330` с такой стороной писать нечего, и тест изолирует именно СКРИПТОВЫЙ гейт
/// `on_kill` (сторона 4). Чужой С фракцией (рядовой убил героя → постоянная вражда пары
/// фракций) покрыт в `tests/logic_alignment_runtime.rs`
/// (`a_subteam_kill_of_a_named_hero_enemies_the_two_factions`).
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

/// Что кампания НАПИСАЛА в таблицу отношений за всю партию — типизированный журнал
/// [`crate::logic::campaign::Campaign::alignment_overrides`].
fn kdr112_overrides() -> Vec<(String, String, alignment::Relation)> {
    crate::logic::campaign::peek(|campaign| campaign.alignment_overrides().to_vec())
        .unwrap_or_default()
}

/// Несколько живых кадров после смерти: акт исполняется планировщиком не мгновенно —
/// `start()` и первый `update()` стоят в разных кадрах ([`crate::logic::pol::sched`]).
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

// ==================== Лента отношений: слушатель `sub_510CB0` ====================
//
// Владелец «не видит никаких отношений с фракциями»: сам механизм в порту есть
// (`alignment.txt`, акт `alignment()`, враждебность ИИ, иконки, сейв-оверрайды), а СТРОКИ
// в ленте сообщений не было, потому что слушатель
// `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`, vtable `0x68FBE4`, слот 0)
// не переносился. Контракт снят с бинаря (idalib, 2026-09-22):
//
// * писатель `sub_577D30(A,B,rel)` вызывает слушателей слотом 0 с грузом
//   `{A@+0, B@+12, rel@+24}` ([ДИЗ 0x577840: `operator=(v6, a2)`, `operator=(v7, a3)`,
//   `v8 = a4`]) ТОЛЬКО на изменившемся направлении: гейт `cur != rel`
//   ([ДИЗ 0x577DFD]) стоит ВЫШЕ рассылки, no-op не уведомляет никого;
// * слушатель молчит, когда СЫРОЕ имя-адресат `A == "player"`
//   ([ПСК 0x510CB0: `char_traits::compare` с литералом "player", молчаливый выход]), —
//   поэтому акт `alignment(A,B,rel)` с игроком даёт ОДНУ строку (от вызова `(B,A)`),
//   а пара без игрока — ДВЕ, по одной на направление;
// * слово: `0 -> lgc_neutrals`, `1 -> lgc_enemies`, `2 -> lgc_friends`
//   ([ДАН str_res.txt:181-183] «%s - %s - враги/нейтральное отношение/союзники»);
//   четвёртая ветка слушателя («unknown_relation») в порту недостижима — `Relation`
//   ровно из трёх вариантов;
// * ОБА имени резолвятся в display-имена таблицы ([ДИЗ 0x510d8c..0x510d93: `sub_576080`
//   + `sub_576100`, поиск по карте `manager+0x68`, subteam -> колонка `name`]), строка
//   собирается шаблоном ([ДИЗ 0x510da6 `sub_5230E0`] + [0x510dd3 `sub_492000`], первый
//   `%s` — display-имя А) и уходит в ленту ([0x510ddf `sub_56E350`]) — в порту это
//   [`crate::logic::str_res::format2`] + [`GameScene::post_message`].

/// Golden-слово из ШИПНУТОГО `str_res.txt` — через настоящий парсер порта поверх
/// настоящих байт.
fn kdr112_golden_word(key: &str) -> String {
    let bytes = crate::shell::Assets::new(game_dir())
        .read_bytes("scripts/logic/str_res.txt")
        .expect("шипнутый str_res.txt читается из пака");
    crate::logic::str_res::StringTable::parse("str_res.txt", &bytes)
        .expect("шипнутый str_res.txt разбирается")
        .resolve(key)
}

/// Golden-display-имя из ШИПНУТОГО `alignment.txt` — cp1251-байты колонки `name`
/// декодируются тем же путём, каким рисуются русские строки таблиц.
fn kdr112_golden_name(subteam: &str) -> String {
    let bytes = crate::shell::Assets::new(game_dir())
        .read_bytes("scripts/logic/alignment.txt")
        .expect("шипнутый alignment.txt читается из пака");
    alignment::Alignment::parse(&bytes)
        .expect("шипнутый alignment.txt разбирается")
        .get(subteam)
        .unwrap_or_else(|| panic!("в alignment.txt нет строки {subteam}"))
        .name
        .clone()
}

/// Строки-отношения в ленте: шаблон «%s - %s - слово» узнаётся по своему хвостовому
/// слову — чужие строки ленты («%s: обнаружен враг!!!», «В журнал добавлена запись») на
/// него не похожи.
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

// ПОЗА ЧЕРЕЗ ПЕРЕХОД — живой прогон владельца 2026-08-16, три перехода подряд:
// «включил бег, перешёл на china_town — выключился бег; включил опять, вернулся на h_house —
// сбросился; перешёл на зону развлечений — там опять сбросился».
//
// Диагноз В ЧИСЛАХ, снятый до правки (временный тест, печатавший позу на каждом шаге):
//
//   шаг 0, спавн h_house         gait=Walk  stance=SimpleStand  can_run=true can_crouch=true
//   шаг 1, нажали бег            gait=Run   stance=SimpleStand
//   шаг 1', `Squad::form`        SquadMember { person, label, items }  ← полей позы НЕТ ВООБЩЕ
//   шаг 2, после `Squad::land`   gait=Walk  stance=SimpleStand         ← бег потерян
//
// То есть терялось НЕ в `land` и не в переходе: переносимая структура просто не имела, чем
// нести позу, и на той стороне тело собиралось заново с дефолтом конструктора `sub_545720`
// («шаг / стоя»). В оригинале терять нечего — `UsualLevelEnter` слот 1 (`sub_5107C0`) тела не
// конструирует, только переставляет.

/// Индекс единственного отрядного тела — тот же фильтр, что у `GameScene::squad_body_indices`.
fn squad_body(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            placement.team == squad::PLAYER_TEAM && placement.section == Section::People
        })
        .map(|(number, _)| number)
        .expect("h_house/china_town must carry exactly one player body")
}

// Review fixes -- real-corpus regression tests for the wiring `pick.rs`/`cursor_manager.rs`/
// `squad.rs`'s own pure-function tests cannot see (event plumbing, real camera framing, real
// occupancy).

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

// ==================== `R6`: прицел и трассировка ====================
//
// Пять проверок задачи. Каждая гоняет НАСТОЯЩИЙ путь игры: карта грузится целиком, автобус
// ставится глаголом `spawnz` из очереди актов (тем же, каким его ставит вступительная сцена),
// мышь двигается событием `UiEvent::CursorPosition`, выстрел начинается той же дверью, в
// которую заходят и клавиша, и ИИ.

/// `h_house` с автобусом на карте: `armored_vechicle` стоит в таблице расстановки с ПУСТОЙ
/// фазой, то есть попадает на карту только скриптом. Вместимость `6`, сторона `enemy`
/// (`Scripts/Logic/tech.txt`, `Scripts/Spawn/h_house.txt`) — значит и пассажиров ему дают из
/// врагов той же стороны, иначе слот 3 (`sub_5804D0`) откажет.
///
/// ⛔ **`None` означает РОВНО ОДНО: файлов игры нет.** Всё остальное — паника с внятным
/// текстом. Это правило 9 реестра ошибок с другой стороны: стенд, который «не собрался» и
/// тихо вернул `None`, оставил бы проверки зелёными навсегда, ничего не измерив. Уйдёт строка
/// `armored_vechicle` из таблицы расстановки или сломается очередь актов — обязано упасть
/// здесь и назвать причину, а не позеленеть у вызывающего.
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
    let mut scene = real_h_house()?;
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

/// Настоящее движение мыши: событие, а не запись в поле. Гоняет кадровую цепочку курсора
/// (`GameForm::updateCursor`) и отдаёт номер тела под курсором, если оно там есть.
fn r6_move_mouse_and_pick(scene: &mut GameScene, at: (f64, f64)) -> Option<usize> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.on_event(UiEvent::CursorPosition { physical: at }, &mut ctx);
    let _ = scene.debug_cursor_over_pick(800, 600);
    match scene.cursor_pick {
        Some(Pick::Body { id, .. }) => Some(id as usize),
        _ => None,
    }
}

/// Навести камеру на тело и поставить курсор в середину кадра так, чтобы луч в него попал.
/// Отдаёт `true`, если попал: у тела в доме между камерой и фигурой может встать геометрия, и
/// проверке нужен тот, кого луч действительно находит.
fn r6_aim_cursor_at(scene: &mut GameScene, body: usize) -> bool {
    let position = scene.body(body).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    scene.frame_size = (800, 600);
    scene.tactical_cursor = true;
    r6_move_mouse_and_pick(scene, (400.0, 300.0)) == Some(body)
}

/// Пара «стрелок — цель», по которой выстрел проходит: линия чиста, очки хода и патроны есть.
/// Линию спрашивает ПРЯМО этот помощник — [`GameScene::ai_can_fire`] линии больше
/// не измеряет (цена хода и патроны: у фабрики `sub_5B71A0` такой двери нет), а стенду
/// «кто перехватывает пулю» нужна именно чистая линия. Кандидатка — широкая
/// ([`Self::line_bodies_for_shot`], шаг 2 `sub_5B9540`).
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

/// Линия «глаза → глаза» с широкой кандидаткой — тот вопрос, который стенды
/// R6/KDR-27 задают вручную с тех пор, как `ai_can_fire` перестал его понимать.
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
        Some(&scene.world_trace),
        &scene.line_bodies_for_shot(shooter, &[target]),
    )
}

/// Поставить `blocker` ровно посреди отрезка «стрелок — цель», так чтобы его цилиндр
/// наведения ДЕЙСТВИТЕЛЬНО пересекал луч.
///
/// ⚠️ **Высоту задаём руками, чтобы проверка была честной при любой позы стрелка и цели:**
/// луч выстрела порт ведёт на «уровне глаз» [`vision::eye_height`] (`z + 1.8` стоя,
/// `z + 1.2` сидя — [ДИЗ sub_581870]), а цилиндр наведения тела
/// ([`pick::BODY_PICK_HEIGHT`]) высотой `1.9` от СТУПНЕЙ. До KDR-107 глаз был `z + 3.8`
/// (перепутанные ветки `sub_581870`), луч шёл над любым телом, и помеху приходилось
/// поднимать на высоту луча; после исправления лучший пересекает цилиндр и без ручного
/// подъёма, но проверка оставляет явную постановку — она задаёт ПОЗИЦИЮ помехи, а не
/// высоту глаза.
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

/// Патроны в стволе стрелка — наблюдаемое «пуля вылетела»: [`GameScene::fire_one_bullet`]
/// списывает ровно один патрон ПОСЛЕ того, как трассировка ответила «линия чиста», и не
/// списывает ничего, когда отказала.
fn r6_rounds_left(scene: &GameScene, body: usize) -> Option<i32> {
    GameScene::active_weapon_slot_of(scene.try_body(body)?, &scene.item_tables)
        .and_then(|(_slot, rounds)| rounds)
}

/// Зарядить стрелку полный магазин, чтобы «сколько осталось» вообще было наблюдаемо
/// (у тела расстановки счётчик патронов может быть не заведён вовсе).
fn r6_load_magazine(scene: &mut GameScene, body: usize, rounds: i32) -> bool {
    let Some(slot) = scene
        .try_body(body)
        .and_then(|placement| GameScene::active_weapon_slot_of(placement, &scene.item_tables))
        .map(|(slot, _)| slot)
    else {
        return false;
    };
    let Some(placement) = scene.try_body_mut(body) else {
        return false;
    };
    carried::set_rounds(&mut placement.inventory, slot, rounds)
}

// Правка аудита §D п.22 — ПКМ в интерфейсе (доказанные потребители оригинала).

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

/// Скан холста за точкой, где HUD отвечает данным `HudHit::Widget(name)`. Хит-тест оригинала
/// видит только ВИДИМЫЕ виджеты — скан по видимости и идёт: `weapon_icon` появляется лишь при
/// непустых руках выделенного бойца.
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

/// Разложить HUD так же, как это делает клик (`GameScene::handle_hud_right_click`:
/// `layout(800,600)` + `sync`) — иначе скан точек шёл бы по неразложенному листу.
fn lay_out_hud_for_clicks(scene: &mut GameScene) {
    let state = scene.hud_state();
    if let Some(hud) = scene.hud.as_mut() {
        hud.layout(800, 600);
        hud.sync(&state);
    }
}

// п.32 аудита (§A4b) — туман войны: рендер-гейт незамеченных врагов.

/// Враг или своя сторона тела `index` (для фильтров тумана в тестах).
fn hostiles_of(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(index, _)| scene.is_hostile_to_player(*index))
        .map(|(index, _)| index)
        .collect()
}

/// Тело, которое отряд сейчас НЕ видит: проход зрения каждого своего тела, как его делает
/// [`GameScene::observe_squad_sight`].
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

// B3 -- the in-game menu (`M` / HUD button 8 / the tail of the `Esc` cascade).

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

/// A whole click at a point of the 800×600 logical interface canvas. Pins the frame size so
/// [`GameScene::interface_point`]'s physical→logical conversion is the identity.
fn click_interface(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) -> SceneCmd {
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((x as f32, y as f32));
    scene.on_event(mouse_event(true), ctx);
    scene.on_event(mouse_event(false), ctx)
}

/// `QuestionBox.txt`: sheet `0,0,313,127` centred at `(243, 236)`, `yes` `40,99,95,123`,
/// `no` `150,99,205,123`.
const YES_BUTTON: (i32, i32) = (243 + 67, 236 + 111);

const NO_BUTTON: (i32, i32) = (243 + 177, 236 + 111);

// F5 -- `B` is the active-item SOURCE toggle (`sub_56B780`), not an inventory key.

/// A scene ctx the key tests can drive `on_event` with.
fn silent_ctx<'a>(sound: &'a SilentPlayer, text: &'a TextRenderer) -> SceneCtx<'a> {
    SceneCtx {
        sound,
        text,
        present: None,
    }
}

/// Every occupied slot of [`a_body_with_a_gappy_storage`] — the whole of group `8`, ring or
/// not. Slot `1` (the head) is IN group 8, so the hands slot is not the first entry.
const GAPPY_OCCUPIED: [usize; 7] = [1, 3, 22, 24, 25, 26, 27];

/// The slots `[`/`]` really stop on — [`GAPPY_OCCUPIED`] minus everything that cannot be held
/// in the hands (`sub_52D0E0` case 3: the helmet `16`, the CARTRIDGES `2` and the key `128` are
/// all out) **minus the hands slot `3` itself** (the cursor step's fourth condition,
/// [`GameScene::fast_access_ring`]).
const GAPPY_RING: [usize; 3] = [24, 26, 27];

/// The selected player body of `h_house`, with a deterministic storage: a helmet on the head,
/// a loaded gun in the hands, and a backpack holding cartridges, an EMPTY slot, a grenade, a
/// key and a medikit.
///
/// F5 review fix 2: **slot `1` is occupied on purpose.** Without it the fixture's lowest
/// occupied slot WAS the hands slot `3`, so `iter_group(Group::Hands)` and
/// `iter_group(Group::Everything)` returned the same answer and the mutation swapping them
/// passed the whole suite. With a head item the two disagree — `Some(3)` against `Some(1)` —
/// and [`GameScene::active_item_slot`]'s "the hands, and only the hands" is really pinned.
///
/// The gap at slot `23` is the other half: it is what proves the cursor skips empty slots
/// instead of counting indices.
///
/// The CARTRIDGES at `22` and the KEY at `25` are the owner's bug report made
/// into a fixture — both are occupied slots of group `8` that the ring must step over, and
/// both were stops of the ring until the `sub_52D0E0` filter went in. `du` and
/// `standart_medikit` are shipped rows, so the weapon and the medikit resolve against the real
/// tables.
///
/// 2026-08-14, round 3: the SHIELD at `27` exists so the ring still has THREE stops after the
/// hands slot was dropped out of it ([`GameScene::fast_access_ring`]). With two, `[` and `]`
/// produce the same sequence and the direction/wrap assertions below would measure nothing.
fn a_body_with_a_gappy_storage(scene: &mut GameScene) -> usize {
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house names a player-team body");
    assert!(scene.debug_select_by_hex(anchor));
    let body = scene.selected().expect("the hex select must have taken");
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(28);
    // Slot 1 = `Group::Head`'s only slot, and the lowest slot group 8 covers.
    storage.place(1, carried::Carried::Armor("helmet".to_owned()));
    storage.place(
        3,
        carried::Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            // Short of `du`'s own magazine, so the reload predicate has something to say.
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

/// Каждый слот тела, чей предмет РИСУЕТСЯ в руке, с видом, которым он рисуется.
///
/// Раньше это поле [`PopulationPlacement`] (`prop_kinds`, слот → вид), и оно же было дефектом:
/// ключом был слот, поэтому переложенный предмет из карты выпадал. Теперь карта уровня
/// ([`GameScene::prop_kinds`]) ключуется моделью, а «в каком слоте что» тесты считают здесь —
/// прямо из инвентаря, как это делает и сама игра.
fn prop_slots(scene: &GameScene, body: usize) -> Vec<(usize, usize)> {
    scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .filter_map(|(slot, item)| Some((slot, scene.prop_kind_of(item)?)))
        .collect()
}

// `path_grid` (hex overlay layer 0) — `docs/audit/recon-path-preview.md`.
//
// ⚠️ Every test below drives the MOUSE ITSELF, through `on_event`, and never calls the scene's
// internal route builder. That is deliberate and it is paid for: twice in this project a full
// `cargo test --lib` went green over a change because the FORMULA was covered and the PATH TO
// IT was not.

/// Экранные точки кадра 800×600 на `h_house`, которые трассируются в гекс, ДОСТИЖИМЫЙ для
/// выделенного бойца. Записаны, а не пересчитываются в каждой проверке нарочно: проверка,
/// переставшая что-либо накрывать, обязана УПАСТЬ, а не молча крутить пустой цикл.
///
/// **Чем снимается:** [`sweep_h_house_hex_points`] — `--ignored`, печатает готовые строки для
/// вставки сюда. Четвёрку он отбирает «самой дальней точкой», чтобы четыре проверки щупали
/// четыре разных места кадра; гексы у них обязаны быть разными.
///
/// **Когда переснимать:** всякий раз, когда сдвинулась камера захода или расстановка — она
/// наводится на выделенного бойца, а он садится в клетку зоны `player` по жребию. Это НЕ
/// поломка проверок: они и должны падать, когда вид уехал. С 2026-08-19 по 2026-08-22 так
/// вышло семь раз; летопись причин — `docs/history/` (последняя запись
/// `2026-08-22-section-order.md`, порядок секций расстановки).
const H_HOUSE_HEX_POINTS: [((i32, i32), usize); 4] = [
    ((380, 220), 1787),
    ((80, 560), 939),
    ((600, 60), 2862),
    // Переснято свипом 2026-09-28 (та же процедура `sweep_h_house_hex_points`,
    // что предусмотрена для «четвёрка перестала попадать»): точка (120,240) после
    // правки трассера «проскок навесов» (23.09, баг 18) ложится на соседний 1249 —
    // свип вернул тот же гекс 1248 свежей координатой.
    ((160, 360), 1248),
];

/// One physical mouse move, as the window really reports it.
fn move_mouse(scene: &mut GameScene, ctx: &mut SceneCtx<'_>, x: i32, y: i32) {
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (x as f64, y as f64),
        },
        ctx,
    );
    // The FRAME that follows the move: `GameForm::updateCursor` (`0x570DA0`), which the port
    // runs from `Self::interface_overlay` once per rendered frame and which refreshes both the
    // pick and this frame's cursor manager. A headless test has no frame, so it stands in for
    // one -- this is the scene's own call, not a re-implementation of it. Without it the click
    // below would act on a manager nothing ever computed.
    scene.refresh_cursor_manager(800, 600);
}

/// `h_house` framed at 800×600 with the mouse driven by events, i.e. the state the level is
/// really in when a player moves the mouse over it. The level already enters with its one squad
/// member selected (`PLAN.md` F1), so nothing here has to select anything by hand.
fn h_house_with_a_mouse() -> Option<GameScene> {
    let mut scene = real_h_house()?;
    scene.frame_size = (800, 600);
    Some(scene)
}

/// M8 block 8 helper: the player's own body and a shipped ROBOT on the same map, or `None`
/// when this level places no robot at all (8 of the 32 shipped maps do not).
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
            // Only the one-cell robots can be hacked without walking there first
            // (`hack::needs_approach`), which is what this port refuses to chain.
            && placement.footprint_rings == 0
        })
        .map(|(number, _)| number)?;
    Some((hacker, robot))
}

/// Поставить бойца ВПЛОТНУЮ к цели — в ту самую клетку, до которой его довёл бы подход
/// ([`GameScene::start_hack_approach`]).
///
/// Нужен всем проверкам самого взлома: с 2026-08-29 далёкая цель означает не отказ, а ходьбу
/// ([`crate::logic::hack::needs_approach`]), а эти проверки про бросок, очки и стороны, а не
/// про дорогу. Ходьбу проверяет отдельная — `a_far_robot_is_walked_up_to_before_the_roll`.
fn stand_next_to(scene: &mut GameScene, actor: usize, target: usize) {
    let actor_hex = scene.body(actor).hex;
    let goal = scene
        .blocker_toward(actor_hex, target)
        .expect("волна обязана достать шипнутого робота")
        .from;
    scene.body_mut(actor).hex = goal;
}

// Какой вход вскрывает контейнер. Разведка
// (`docs/superpowers/specs/2026-09-05-kdr79-atm-hack-mode-window-input.md`):
// hack-клик обслуживает ТОЛЬКО сущности (`[ДИЗ 0x562040]`: нет сущности под курсором
// → gf_no_ent_4_hack «Нельзя взломать»), контейнер вскрывается ОБЫЧНЫМ использованием
// (`[ДИЗ 0x5663A0]`: сначала объект под курсором `vtable+8`, потом сущность `vtable+4`).

/// Уличная клетка ВПЛОТНУЮ к гексу банкомата (`sub_566F50`-проверки
/// «вплотную» здесь и в сценариях). Замер по шипнутой карте: гекс банкомата (2744)
/// заперт со всех шести рёбер — «киоск», и его сосед 2651 доступен с улицы
/// (волна от 2652 достигает его за 1 шаг). Проверка соседства стоит в первой
/// проверке, которая этот помощник зовёт.
const ATM_ADJACENT_HEX: usize = 2651;

/// Хакер игрока ВПЛОТНУЮ к банкомату `BMachine` china_town (не НА его гексе: тот
/// заперт со всех сторон, см. [`ATM_ADJACENT_HEX`]) — те же швы, что у сценариев
/// харнесса; мудрость выставляется вызывателем.
fn a_player_hacker_at_the_atm(scene: &mut GameScene, wisdom: i32) -> usize {
    let hacker = scene.debug_spawn_at("stormtrooper_2", ATM_ADJACENT_HEX);
    assert_ne!(hacker, 0, "актёр заспавнился");
    assert!(scene.debug_set_body_team(hacker, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hacker), "свой боец выбирается");
    assert!(scene.debug_set_wisdom(hacker, wisdom));
    hacker
}

// Подход к контейнеру и окно содержимого. Разведка
// клик
// «использовать» строит ходьбу слотом 1 `ObjectUseManager` (`sub_568640`: волна по
// клеткам объекта, путь, `MoveActivity 0x8FBB`), вскрытие живёт слотом 2
// (`sub_567E20`) и срабатывает ПО ПРИБЫТИИ; успех открывает окно-хранилище
// (`sub_5729A0`: тот же лист персонажа с полкой `StoreBoxGround2` вместо пола),
// пол содержимое НЕ получает. До KDR-85/86 клик вскрывал банкомат с любого
// расстояния (n.log:429) и высыпал набор на пол.

/// Фракции, которым строка `player` таблицы выравниваний объявляет вражду
/// ([ДАН] `Scripts/Logic/alignment.txt:1`) — патруль у банкомата рвёт подход
/// (n.log:434-436), поэтому в проверках подхода они нейтральны.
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

/// Клетка в 12..=30 шагах волной от `from` — далёкая, но достижимая. В маленькой
/// замкнутой комнате (сейф) максимальная дистанция меньше 12 — берётся самая
/// дальняя: проверке важна сама ходьба, а не её длина.
fn a_far_reachable_hex(scene: &GameScene, from: usize) -> usize {
    let sealed = scene.sealed_grid.as_ref().expect("карта несёт сетку");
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

/// Уличная клетка ВПЛОТНУЮ к объекту: первый сосед первой его клетки — та клетка,
/// в которую подход и приводит бойца (цель волны с нулевой дистанцией, маршрут
/// пуст). Постановка сюда делает проверку гейта проверкой гейта: ходьбу меряют
/// `a_far_container_is_walked_up_to_before_it_opens` и сценарий kdr85.
fn a_hex_beside(scene: &GameScene, cells: &[(usize, usize)]) -> usize {
    let sealed = scene.sealed_grid.as_ref().expect("карта несёт сетку");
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

/// Puts a body of `scene` on a real, genuinely reachable long route and starts the walk through
/// the scene's OWN click-to-move path. `Some(index)` when a walk is actually running.
///
/// The route is picked off `Self::sealed_grid` -- the very table `start_move_to_cursor` reads --
/// rather than a fresh seal, for the reason `tests/logic_movement.rs` spells out at length.
///
/// ⚠️ **The shipped campaign is replaced by an empty one first, and that is not cosmetic.**
/// Since task D1 the verbs `walk`/`run` really move bodies, and `h_house`'s own opening scene
/// (`__sys.act:449`, `first_scene_act`) contains three `run(...)` calls that fire on the first
/// frames of the level. Since п.2-бис ходьбы пер-тельные и скриптовый `run` больше не
/// отбирает чужой слот; пустая кампания остаётся потому, что сцена-открытие `h_house`
/// (`__sys.act:449`, `first_scene_act`) всё ещё двигает СВОИ тела и добавляет камере
/// посторонние ве́зды — тесту нужна тишина вокруг одной ходьбы.
fn start_a_long_watched_walk(scene: &mut GameScene) -> Option<usize> {
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
    let sealed = scene.sealed_grid.clone()?;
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
    // Every MOVE checkbox on: this body's walk is one the player is meant to WATCH, which is
    // the only case `sub_52AB50` builds an `EntityTake` for.
    scene.camera_mask = hidden_movement::CameraMask::for_computer_turn(ALL_MOVES_SHOWN);
    scene.set_possess_any(true);
    assert!(scene.debug_select_by_hex(start_hex));
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    scene.is_moving().then_some(index)
}

// (N3): три обхода реестра маской `0x0A` -- «кем игрок не командует».
// Первоисточник: `docs/audit/2026-08-24-registry-05-ai-team-byte.md` §3-5.

/// Чья подкоманда на `h_house` вообще есть, -- общий хвост для трёх проверок ниже.
fn a_subteam_of(scene: &GameScene) -> (usize, String) {
    scene
        .bodies()
        .find(|(_, placement)| !placement.subteam.is_empty())
        .map(|(number, placement)| (number, placement.subteam.clone()))
        .expect("на h_house должна найтись запись с непустой подкомандой")
}

/// Отвести все тела, кроме двух рабочих, подальше от сцены броска -- `throw_is_safe` читает
/// ТОЛЬКО позиции, слова записей и подкоманды, так что телепорт ничему другому не мешает.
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

// M11: the assault leaf's seams, against shipped data

/// The shipped level this port's assault work is checked on. `prison` carries ten `assault`
/// placements (`Scripts/Spawn/prison.txt` labels `p_a`/`a_a`/... against `ai.txt`), where
/// `h_house` -- the file's usual corpus level -- carries none at all.
const ASSAULT_LEVEL: &str = "prison";

// M12 (P1-14): the bots, the bus and the alarmist, against shipped data

/// The shipped level the BOT half of P1-14 is checked on. `china_town` carries `a_bot` and
/// `t_bot` rows at phase 0; `h_house` -- this file's usual corpus level -- carries none of the
/// five civilian classes.
///
/// ⚠️ The BUS half is NOT checkable at a level load, on any map. [ДАН] `bus(...)` is the
/// behaviour of exactly two `ai.txt` labels (`china_train1`, `china_train2`), and all 15 spawn
/// rows in the corpus that use them -- `china_town`'s six `city_bus_02*`, `gigamarket`'s three
/// and `police_dept`'s six `city_bus_01*` -- carry an EMPTY `phase` cell, i.e. they belong to
/// `spawnz` (`_bus_turn.act`) and a level load places none of them (`load_population`'s own
/// doc). The classification itself is still asserted body-for-body below; only the "at least
/// one such body exists" half had to go, and it comes back with `PoL::SpawnAct`.
const CIVIL_LEVEL: &str = "china_town";

// гранатная ветка thinkAttack штурмовика (`5A5B10:375-381`) ------------

/// Расстановка «куча игроков» на `h_house`: штурмовик-полицейский с гранатой в подсумке
/// против двух тел, переведённых словом на сторону ИГРОКА (4). Дефект `sub_5B5E50`
/// (любое 2/8-тело у точки запрещает бросок) делает живой бросок возможным только по
/// стороне 4 — а `is_enemy("police", "player")` делает их законными целями боевого
/// фильтра `sub_5B4950`. Дистанция 5.2 — за самозапретом 1.2×4.0 и внутри обзора.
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
    // Штурмовой класс, ствол в руки, граната в рюкзак; активный предмет = РУКИ
    // (быстрый доступ ряда (~a b) сажает курсор на второе оружие кольца).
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
    // Цели — сторона игрока: и цели боевого фильтра, и не запрет для `sub_5B5E50`.
    // Остальных живых тел — туда же: дефект обходит ВСЕ тела 2/8 у точки, чужой
    // прохожий из соседней комнаты запретил бы бросок.
    let others: Vec<usize> = scene.body_numbers().filter(|&n| n != assault).collect();
    for n in others {
        scene.entities.set_team(n, registry::TEAM_PLAYER_SQUAD);
    }
    scene.debug_teleport_body_beside(victim, assault);
    scene.debug_teleport_body_beside(witness, victim);
    // Куча в 5.2 юнитах: жертва с жертвой вплотную (внутри разлёта), метатель за
    // самозапретом 1.2×radius; лицом к куче, чтобы обзор их видел.
    let at = scene.body(assault).position;
    scene.body_mut(victim).position = [at[0] + 5.2, at[1], at[2]];
    scene.body_mut(witness).position = [at[0] + 5.7, at[1], at[2]];
    scene.body_mut(assault).facing_degrees = 90.0;
    (assault, victim, witness)
}

/// Тела-боты [`CIVIL_LEVEL`] — `a_bot`/`t_bot`/`r_bot` строки.
fn bots_of(scene: &GameScene) -> Vec<usize> {
    scene
        .body_numbers()
        .filter(|&body| {
            matches!(
                scene.body(body).behaviour,
                ai_table::Behaviour::AdvertisingBot
                    | ai_table::Behaviour::TradingBot
                    | ai_table::Behaviour::RepairBot
            )
        })
        .collect()
}

/// Один целый ход мирной стороны на `china_town`, отыгранный по кадрам: сколько ботов
/// поменяло клетку и где они стояли. `None` в ответе — файлы игры не подключены.
///
/// Зерно ОБЯЗАТЕЛЬНОЕ, и это не придирка: оба вызывающих гоняют карту по нескольким потокам,
/// потому что на одном счёт сдвинувшихся ботов — жребий (см. `sweep_china_town_bot_walks`).
/// Удобной ветки «возьми зерно по умолчанию» здесь нет, чтобы её нельзя было позвать случайно.
fn china_town_civilian_turn(seed: u32) -> Option<(usize, Vec<(usize, usize)>)> {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    crate::logic::rng::pin_seed(Some(seed));
    let assets = Rc::new(Assets::new(base));
    // Обход «пустая кампания» СНЯТ — рантайм грузит НАСТОЯЩУЮ кампанию, и
    // `china_train_01_spawn` сажает свою пару трамваев на первом `on_start_turn` (как в
    // `the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn`). С подходной
    // клеткой из волны присутствие трамваев ботам больше не мешает: их ~20 клеток из ~1500
    // ничего не запирают, а ход в атаке теперь строится в СВОБОДНУЮ клетку у цели.
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
    let mut scene = GameScene::load(assets, CIVIL_LEVEL)
        .unwrap_or_else(|error| panic!("{CIVIL_LEVEL} must load: {error}"));
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);

    // Where every bot stands before the turn, so its walk can be seen afterwards.
    let bots: Vec<(usize, usize)> = scene
        .body_numbers()
        .filter(|&body| {
            matches!(
                scene.body(body).behaviour,
                ai_table::Behaviour::AdvertisingBot
                    | ai_table::Behaviour::TradingBot
                    | ai_table::Behaviour::RepairBot
            )
        })
        .map(|body| (body, scene.body(body).hex))
        .collect();
    assert!(
        !bots.is_empty(),
        "{CIVIL_LEVEL} must carry bot rows, or this test measures nothing"
    );

    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Civilian.code()).expect("a side code fits"));
    // PINNED, not poked per frame -- see `a_repair_bot_fires_at_a_point_inside_a_real_civilian_turn`
    // for why a flag `GameScene::tick` re-derives away every frame is now a combat FLIP every
    // frame, and what each flip does to every body's move points (`sub_5C39D0`).
    scene.debug_pin_combat_mode(Some(true));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = AiWorld::in_combat(&scene).then(|| side.tick(&mut scene));
        let ticked = ticked.expect("the gate was just forced open");
        // Let whatever was queued actually play, exactly as the driver does.
        scene.tick(frame, &mut ctx);
        frames += 1;
        assert!(
            !ticked.exhausted,
            "the civilian side stalled after {frames} frames, still holding {:?}",
            side.still_holding()
        );
        if ticked.done {
            break;
        }
        assert!(frames < 24000, "the side never played out");
    }

    let moved = bots
        .iter()
        .filter(|(body, hex)| scene.body(*body).hex != *hex)
        .count();
    Some((moved, bots))
}

/// An [`ActiveRotation`] with nothing but its billing state filled in -- the four tests above
/// drive [`ActiveRotation::bill`] directly, which needs no body and no level.
fn billing_fixture(mp_reserve: i32, billing_enabled: bool) -> ActiveRotation {
    ActiveRotation {
        index: 0,
        target_facing: std::f32::consts::PI,
        camera_follows: false,
        mp_reserve,
        billing_mark: 0.0,
        // The shipped `unit_inv.txt`'s own threshold: `turn_angle_for_1mp = 90` folded through
        // `pi/360`, i.e. 45 degrees (`UnitInv::turn_threshold_radians`).
        billing_threshold: std::f32::consts::FRAC_PI_4,
        billing_enabled,
    }
}

// Вторая половина (новая разведка диза): НАСТОЯЩИЙ путь лута с земли —
// use-клик по ТРУПУ. У оригинала клик наполняет `EntityUseManager` (`sub_569380` →
// `sub_56AE20`), боец сам подходит слотом 1 (`sub_5683A0`, `MakeMoveActivity
// 0x8FBB`), по прибытии слот 6 (`sub_56FD70`) зовёт `Accept` — и визитор
// `sub_572110` открывает окно `sub_550E90`: полка земли `UsualGround` вокруг ЦЕЛИ
// (subject формы `sub_587FB0` `this+16`), радиус полки 2.0 (`sub_569660`,
// `0x40000000`; 5.0 из `sub_572110` — радиус `RadiusHeroScroller`, не полки).
// В бою визитор отказывает (`gf_cant_trade`). Деньги из полки — в кошелёк
// (`sub_52C360`), вещи — на курсор.

/// Жертва с деньгами в рюкзаке на соседней клетке, умирает по-настоящему
/// (`debug_kill_body` → `retire_dead_body` → `die_over_hex`): лут рассыпается
/// ±0.45 вокруг гекса смерти, как у владельца («убил Лора — деньги на земле»).
/// Никакой раскладки дропа руками. Возвращает `(номер жертвы, гекс смерти)`.
///
/// Сосед выбирается ДОСТИЖИМЫМ с клетки бойца (дистанция волны 1): первые по
/// индексам соседи уличных клеток бывают «киосками» вроде 2745 — клетками,
/// запертыми со всех шести рёбер, откуда волна не выходит вовсе.
fn a_dead_victim_with_money_beside(scene: &mut GameScene, killer_hex: usize) -> (usize, usize) {
    let sealed = scene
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

// Посадка и езда игроком. Данные: `china_town` ставит при загрузке `jeep`
// (`team = none`, tech.txt: mp 54, capacity 4, dexterity 40 → цена шага 3, drive 35,
// size large) и шестёрку `city_bus_02*` (team enemy, mp 60, dex 40, drive 800).

/// `china_town` с БЕЗДЕЙСТВЕНной кампанией (акты карты держали бы гейт хода) — для тестов
/// посадки и езды. Приём — тот же, что в `tests/logic_carrier_wiring.rs`: рантайм ставится
/// ДО загрузки.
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

/// Боец отряда с механикой: `moru` стоит в стартовой расстановке china_town, его
/// `mechanics = 45` проходит порог jeep (`drive 35`). В отряд переводится швом
/// [`GameScene::debug_set_body_team`] — тем же приёмом, что `a_player_hacker_at_the_atm`;
/// затем телепортируется на поданный гекс.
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

/// Первый свободный гекс из ОБЛОЧКИ габарита носителя ([`carrier::drop_cells`]) — место,
/// куда игрок бы встал, чтобы сесть.
fn a_free_cell_beside(scene: &GameScene, carrier: usize, step_back: usize) -> usize {
    let placement = scene.body(carrier);
    let grid = scene.debug_grid().expect("china_town ships a grid");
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
