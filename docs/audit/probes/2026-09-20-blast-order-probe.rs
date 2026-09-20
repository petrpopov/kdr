//! Проба 2026-09-20 (TD-E05, аудит 2026-09-12-top-down-parity §TD-E05): порядок
//! «взрыв → цепные разрушения» в `GameScene::detonate_grenade`.
//!
//! Гипотеза аудита: `hits` считаются по СНИМКУ health ВСЕХ тел ДО `smash_destructibles`;
//! если разрушение окружения вызывает ВЛОЖЕННЫЙ взрыв (бочка, `CrushType::Blast`), его урон
//! по телам наносится между снимком и присваиванием, и внешний `health_after` (из снимка)
//! этот урон ЗАТИРАЕТ. Порядок оригинала для сверки — `430BD0/401760`.
//!
//! Цепочка пробы: граната → разрушаемый объект → (вложенный взрыв?) → тело рядом.
//!
//! Вердикт по независимым признакам:
//! 1. Счёт детонаций: вложенный взрыв был бы вторым `BOOM` в логе и сдвинул бы
//!    `debug_last_blast_point` с внешней точки посадки на центр объекта.
//! 2. Численно: финальный HP жертвы против предсказания ТОЛЬКО внешнего взрыва
//!    (`blast::deliver` по снимку с фактической точкой посадки). Финал == предсказанию
//!    при (1)=нет вложенного ⇒ цепи нет, затирание недостижимо; финал == предсказанию
//!    при (1)=есть вложенный ⇒ затирание ЕСТЬ (дефект); финал < предсказания ⇒ цепь есть
//!    и не затирается.
//! 3. Код: `destroy_object` у `CrushType::Blast` зовёт только `play_explosion_effect`
//!    (визуал, sub_4A03B0) — урона телам не наносит и `detonate_grenade` не рекурсит.
//!
//! Запуск: cp в crates/kdgame/tests/ и
//! `cargo test -p kdgame --test blast_order_probe -- --test-threads=1 --nocapture`
//! (файл одноразовый, из tests/ удалить после замера).

use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::blast::{deliver, BlastTarget};
use kdgame::logic::carried::Carried;
use kdgame::logic::death::Group;
use kdgame::logic::explosion::Blast;
use kdgame::logic::unit_inv::UnitInv;
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    base.join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file()
}

fn level(base: &Path, name: &str) -> Option<GameScene> {
    let assets = Rc::new(Assets::new(base.to_path_buf()));
    let options = DebugOptions {
        possess_any: true,
        sandbox: true,
        ..DebugOptions::default()
    };
    GameScene::load_debug(
        assets,
        name,
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

/// Значения shipped-конфига — те же, что `tests/logic_blast.rs::shipped()`; предположение
/// пробы: `unit_inv` сцены равен им (при расхождении числовой признак врёт — это оговорено
/// в выводе).
fn shipped_inv() -> UnitInv {
    UnitInv {
        hex_cost_factor1: 10.0,
        hex_cost_factor2: 1.2,
        hex_cost_factor3: 100.0,
        hex_cost_run_factor: 1.31,
        hex_cost_crouch_factor: 2.0,
        turn_angle_for_1mp: 90.0,
        mps_for_pose_change: 7,
        max_weight_factor: 2.5,
        mps_for_turn_strength_factor: 1.5,
        mps_for_turn_weight_factor: 1.1,
        movepoints_for_use: 3,
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        accuracy_common_factor: 1.0,
        accuracy_unit_factor: 1.2,
        accuracy_ammo_factor: 1.0,
        accuracy_distance_factor: 1.0,
        accuracy_distance_power: 1.1,
        accuracy_weapon_value: 1.01,
        accuracy_weapon_factor: 100.0,
        accuracy_sit_factor: 0.25,
        snapshot_accuracy_factor: 2.0,
        autoshot_accuracy_factor: 2.5,
        accuracy_fall_factor: 1.0,
        accuracy_min_scatter: 0.3,
        accuracy_max_scatter: 0.6,
        grenade_max_bounce: 1,
        grenade_throw_factor1: 7.0,
        grenade_throw_factor2: 0.07,
        grenade_throw_factor3: 10.0,
        grenade_throw_factor4: 10.0,
        grenade_accuracy_factor: 90.0,
        grenade_distance_factor: 3.3,
        explosion_damage_base: 70.0,
        damage_fall_off_factor: 10.0,
    }
}

/// army_grenade из grenades.txt: range 5, 90 strike + 5 flame — как `Blast::from_grenade`.
fn army_blast(point: [f32; 3]) -> Blast {
    Blast {
        point,
        radius: 5.0,
        damage: [(1, 90.0), (6, 5.0), (0, 0.0)],
    }
}

#[test]
fn blast_order_probe() {
    let base = game_dir();
    if !corpus_available(&base) {
        panic!("required corpus unavailable");
    }

    // -- Фаза A: скан разрушаемых по картам — есть ли вообще CrushType::Blast («бочка») ------
    for map in ["h_house", "china_town"] {
        let Some(scene) = level(&base, map) else {
            println!("SCAN {map}: не грузится");
            continue;
        };
        let all = scene.debug_destructibles();
        let blast_objects: Vec<_> = all.iter().filter(|(_, crush, ..)| crush == "Blast").collect();
        println!(
            "SCAN {map}: разрушаемых {}, из них Blast {}",
            all.len(),
            blast_objects.len()
        );
        for (name, crush, hp, hex, destroyed) in all.iter().take(12) {
            println!("  {name:>24} crush={crush:>6} hp={hp} hex={hex} destroyed={destroyed}");
        }
        for (name, crush, hp, hex, destroyed) in &blast_objects {
            println!("  BLAST-OBJ {name} crush={crush} hp={hp} hex={hex} destroyed={destroyed}");
        }
    }

    // -- Фаза B: цепочка на h_house. Докат гранаты (физика оригинала) детерминирован и уносит
    // посадку на ~2.5 от точки прицела, поэтому конфигурацию «бросальщик + жертва вплотную к
    // Blast-объекту» ищем перебором кандидатов (hp <= 100) и соседних гексов; каждый бросок
    // — реальная детонация со СВОЕЙ сверкой «предсказание только внешнего взрыва ↔ факт».
    let Some(mut scene) = level(&base, "h_house") else {
        panic!("h_house обязан грузиться для цепочки");
    };
    let grid = scene.debug_grid().expect("h_house ships a grid").clone();

    // Бросальщик и жертва: два ходячих тела с пулом HP (приём KDR-145: сила 90 под бросок).
    let walkers: Vec<usize> = scene
        .bodies()
        .filter(|(_, body)| body.health.is_some())
        .map(|(index, _)| index)
        .collect();
    println!("CHAIN: тел с HP: {}", walkers.len());
    assert!(walkers.len() >= 2, "нужны бросальщик и жертва: {:?}", walkers);
    let (thrower, victim) = (walkers[0], walkers[1]);
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    println!("CHAIN: thrower=#{thrower} victim=#{victim}");

    let mut candidates: Vec<(String, String, i32, usize, bool)> = scene
        .debug_destructibles()
        .into_iter()
        .filter(|(name, crush, hp, ..)| {
            *crush == "Blast" && *hp <= 100 && !name.starts_with("strlamp")
        })
        .collect();
    candidates.sort_by_key(|(_, _, hp, _, _)| *hp);
    assert!(
        !candidates.is_empty(),
        "на h_house есть Blast-объекты с hp <= 100 (cartonbox_*, trash*, msrailing)"
    );

    'search: for (obj_name, obj_crush, obj_hp, obj_hex, _) in &candidates {
        let Some((gx, gy)) = grid.coords(*obj_hex) else {
            continue;
        };
        let obj_centre = grid.hex(gx, gy).expect("гекс в сетке").center;
        let mut neighbours = (0..6).filter_map(|dir| grid.neighbour(gx, gy, dir));
        let Some(first_hex) = neighbours.next() else {
            continue;
        };
        let throw_hexes = std::iter::once(first_hex).chain(neighbours.take(1));
        for throw_hex in throw_hexes {
            if !(scene.debug_teleport_body(thrower, throw_hex)
                && scene.debug_teleport_body(
                    victim,
                    (0..6)
                        .filter_map(|dir| grid.neighbour(gx, gy, dir))
                        .find(|&hex| hex != throw_hex)
                        .unwrap_or(*obj_hex),
                ))
            {
                continue;
            }
            let Some((_, victim_body)) = scene.bodies().find(|(i, _)| *i == victim) else {
                println!("TRY {obj_name}: жертва погибла раньше времени -- стоп");
                break 'search;
            };
            let hp_at_throw = victim_body.health.expect("жертва с HP");
            let victim_target = BlastTarget {
                id: victim as u32,
                position: victim_body.position,
                resistances: victim_body.resistances,
                health: hp_at_throw,
            };
            // Граната расходуется броском — новая в руку на каждую попытку.
            let hands = Group::Hands
                .range(scene.body(thrower).inventory.slot_count())
                .start;
            scene
                .body_mut(thrower)
                .inventory
                .place(hands, Carried::Grenade("army_grenade".to_owned()));
            if !scene.debug_throw_between(thrower, obj_centre) {
                println!("TRY {obj_name} гекс {throw_hex}: бросок отклонён");
                continue;
            }
            scene.debug_finish_throw();
            let landing = scene
                .debug_last_blast_point()
                .expect("детонация записала точку");
            let destroyed_now = scene
                .debug_destructibles()
                .into_iter()
                .find(|(name, ..)| name == obj_name)
                .map(|(.., destroyed)| destroyed)
                .expect("объект всё ещё в реестре");
            let outer_only = deliver(&army_blast(landing), &shipped_inv(), &[victim_target]);
            let predicted_after = outer_only
                .first()
                .map(|hit| hit.health_after.current)
                .unwrap_or(hp_at_throw.current);
            let actual_after = scene
                .bodies()
                .find(|(i, _)| *i == victim)
                .and_then(|(_, b)| b.health)
                .map(|h| h.current)
                .unwrap_or(0);
            let nested_blast_happened = scene.debug_last_blast_point() != Some(landing);
            println!(
                "TRY {obj_name}(hp {obj_hp}) с гекса {throw_hex}: посадка {landing:?}, \
                 разрушен: {destroyed_now}, жертва hp {before} -> предсказание внешнего \
                 {predicted_after}, факт {actual_after}, вложенный BOOM: \
                 {nested_blast_happened}",
                before = hp_at_throw.current,
            );
            if !destroyed_now {
                continue;
            }
            // -- Верdict на конфигурации, доломавшей «бочку» -------------------------------
            println!(
                "VERDICT: дистанция жертвы до посадки {:?}",
                scene.body(victim).position.map(|v| (v * 100.0).round() / 100.0)
            );
            if nested_blast_happened {
                println!(
                    "VERDICT: ВЛОЖЕННЫЙ ВЗРЫВ ЕСТЬ -- hp факт {actual_after} против внешнего \
                     предсказания {predicted_after}: {}",
                    if actual_after == predicted_after {
                        "ЗАТИРАНИЕ ПОДТВЕРЖДЕНО (дефект TD-E05) -- ЧИНИТЬ"
                    } else {
                        "урон не затёрт, порядок иной, чем предполагал аудит"
                    }
                );
            } else if actual_after == predicted_after {
                println!(
                    "VERDICT: ОТРИЦАТЕЛЬНЫЙ результат -- цепи «бочка → вложенный взрыв» в \
                     порту НЕТ (destroy_object у Blast играет только эффект sub_4A03B0, \
                     урона телам не наносит и detonate_grenade не рекурсит), снимку \
                     health_after затирать нечего; дефект TD-E05 не воспроизводится"
                );
            } else {
                println!(
                    "VERDICT: hp факт {actual_after} != внешнее предсказание \
                     {predicted_after} без вложенного BOOM -- сверить unit_inv сцены с \
                     shipped-литералом пробы либо искать иной источник урона"
                );
            }
            break 'search;
        }
    }
}
