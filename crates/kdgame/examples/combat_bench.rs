//! Массовая стрельба боевой арифметики по настоящим поставочным таблицам — сотни выстрелов, десятки бросков гранат и взрыв на десять тел, — чтобы выявить числа баланса без запуска игры.
//!
//! Использование: `cargo run -q -p kdgame --release --example combat_bench`

use std::path::PathBuf;

use glam::Vec3;
use kdgame::data::Assets;
use kdgame::logic::accuracy::{self, FireMode, ShotInputs};
use kdgame::logic::attack::{self, Shooter, Target};
use kdgame::logic::blast::{self, BlastHit, BlastTarget};
use kdgame::logic::damage::Resistances;
use kdgame::logic::explosion::Blast;
use kdgame::logic::grenade;
use kdgame::logic::health::Health;
use kdgame::logic::items::ItemTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::unit_inv::{self, UnitInv};

const SHOTS_PER_COMBO: u32 = 300;
const THROWS_PER_COMBO: u32 = 20;
const DISTANCES: [f32; 3] = [5.0, 20.0, 50.0];
const THROW_DISTANCES: [f32; 2] = [5.0, 15.0];
const UNIT_ACCURACY: f32 = 50.0;
const THROW_DEXTERITY: i32 = 50;
const THROW_STRENGTH: i32 = 50;
const TARGET_HP: i32 = 100;

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let assets = Assets::new(base);

    let tables = ItemTables::load(&assets)
        .expect("failed to load Scripts/Logic item tables (weapons.txt / grenades.txt)");
    let inv_load = unit_inv::load(&assets).expect("failed to load Scripts/pol/unit_inv.txt");
    let inv: &UnitInv = &inv_load.inv;

    // Раздел 1: выстрелы
    println!("== Section 1: Shots ==");
    println!(
        "{:<18} {:>4} {:>4} {:>5} {:>8} {:>5} {:>8} {:>8} {:>8} {:>5}",
        "weapon",
        "dist",
        "mp",
        "acc%",
        "hits/300",
        "hit%",
        "avg_dmg",
        "min_dmg",
        "max_dmg",
        "kills"
    );
    println!("{}", "-".repeat(80));

    // Каждое оружие испытывается С патроном, подобранным по калибру так, как делают собственные комплекты игры: базовый слот урона — `weapon.basic + ammo.basic` и берёт свой ТИП из патрона, так что голое оружие не наносит ничего и испытывалось бы строкой нулей.
    let weapons: Vec<_> = tables
        .weapons
        .iter()
        .filter_map(|(name, w)| {
            let ammo = tables
                .ammunition
                .values()
                .find(|a| a.caliber == w.caliber && a.basic_damage + w.basic_damage > 0)?;
            Some((name, w, ammo))
        })
        .take(8)
        .collect();

    let mut rng = Lehmer::new(1);
    let mut total_shots = 0u64;

    for (name, weapon, ammo) in &weapons {
        for &dist in &DISTANCES {
            let mut hits = 0u32;
            let mut total_damage = 0i64;
            let mut min_damage = i32::MAX;
            let mut max_damage = i32::MIN;
            let mut kills = 0u32;

            for _ in 0..SHOTS_PER_COMBO {
                let shooter = Shooter {
                    muzzle: Vec3::ZERO,
                    weapon,
                    ammo: Some(ammo),
                    unit_accuracy: UNIT_ACCURACY,
                    sitting: false,
                    current_mp: 10_000,
                    fixed_accuracy: None,
                };
                let health = Health::full(TARGET_HP);
                let target = Target {
                    aim: Vec3::new(dist, 0.0, 0.0),
                    armor: None,
                    from_rear: false,
                    resistances: Resistances::default(),
                    health,
                    vehicle: false,
                };

                match attack::resolve_shot(
                    inv,
                    &shooter,
                    &target,
                    FireMode::Aimed,
                    None,
                    &[],
                    &mut rng,
                ) {
                    Ok(resolved) => {
                        if resolved.hit {
                            hits += 1;
                            // Весь блок, а не один слот: что тело на самом деле потеряло.
                            if let Some(block) = resolved.damage {
                                let dmg = block.health_lost;
                                total_damage += dmg as i64;
                                min_damage = min_damage.min(dmg);
                                max_damage = max_damage.max(dmg);
                            }
                            if resolved.died {
                                kills += 1;
                            }
                        }
                        total_shots += 1;
                    }
                    Err(_) => {
                        // Режим недоступен или не хватает MP — пропускаем молча.
                    }
                }
            }

            let avg_dmg = if hits > 0 {
                total_damage as f64 / hits as f64
            } else {
                0.0
            };
            let hit_pct = hits as f64 / SHOTS_PER_COMBO as f64 * 100.0;
            let min_d = if hits > 0 { min_damage } else { 0 };
            let max_d = if hits > 0 { max_damage } else { 0 };

            println!(
                "{:<18} {:>4.0} {:>4} {:>5.1} {:>8} {:>5.1} {:>8.2} {:>8} {:>8} {:>5}",
                name,
                dist,
                weapon.mp_to_shot,
                attack_accuracy_for_weapon(inv, weapon, Some(ammo), dist),
                hits,
                hit_pct,
                avg_dmg,
                min_d,
                max_d,
                kills
            );
        }
    }

    // Раздел 2: броски
    println!();
    println!("== Section 2: Throws ==");
    // `acc%` — собственный шанс ФОРМУЛЫ, а `scatter_r` — круг, который она оставляет после сжатия на `1 - acc/100`; `mean_miss` — на сколько реально приземления выборки ушли от точки прицеливания. Точность от гранаты НЕ зависит вовсе (`grenade::throw_accuracy_percent` берёт только константы unit_inv, ловкость бросающего и дистанцию), поэтому каждая строка на данной дистанции должна показывать ОДИН И ТОТ ЖЕ `acc%` — таблица с одним наблюдаемым разбросом читалась бы так, будто гранаты различаются точностью.
    //
    // Колонки `on_aim%` больше нет: бросок — не проход/провал, а разброс (см. `blast::resolve_throw`), так что «упала ровно в цель» бывает только при 100% точности.
    println!(
        "{:<20} {:>4} {:>10} {:>5} {:>10} {:>10} {:>10}",
        "grenade", "dist", "max_throw", "acc%", "scatter_r", "mean_miss", "max_miss"
    );
    println!("{}", "-".repeat(82));

    let grenades: Vec<_> = tables.grenades.iter().take(5).collect();
    let mut total_throws = 0u64;

    for (name, _grenade) in &grenades {
        let max_throw = grenade::max_throw_distance(inv, THROW_STRENGTH);
        for &dist in &THROW_DISTANCES {
            let aim = [dist, 0.0, 0.0];
            let mut scatter_radius = 0.0f32;
            let mut formula_percent: i32 = 0;
            let mut miss_total = 0.0f64;
            let mut miss_max = 0.0f32;
            let mut sampled = 0u32;

            for _ in 0..THROWS_PER_COMBO {
                match blast::resolve_throw(
                    inv,
                    THROW_DEXTERITY,
                    THROW_STRENGTH,
                    dist,
                    aim,
                    &mut rng,
                ) {
                    Ok(resolved) => {
                        formula_percent = resolved.accuracy_percent;
                        scatter_radius = resolved.scatter_radius;
                        let (dx, dy) = (resolved.landing[0] - aim[0], resolved.landing[1] - aim[1]);
                        let miss = (dx * dx + dy * dy).sqrt();
                        miss_total += f64::from(miss);
                        miss_max = miss_max.max(miss);
                        sampled += 1;
                        total_throws += 1;
                    }
                    Err(_) => {
                        // Вне дальности — пропускаем.
                    }
                }
            }

            let mean_miss = if sampled == 0 {
                0.0
            } else {
                miss_total / f64::from(sampled)
            };

            println!(
                "{:<20} {:>4.0} {:>10.2} {:>5} {:>10.2} {:>10.2} {:>10.2}",
                name, dist, max_throw, formula_percent, scatter_radius, mean_miss, miss_max
            );
        }
    }

    // Раздел 3: взрывы
    println!();
    println!("== Section 3: Explosions ==");
    println!(
        "{:>4} {:>8} {:>12} {:>12} {:>5} {:>10}",
        "dist", "falloff", "health_lost", "health_after", "died", "torn_apart"
    );
    println!("{}", "-".repeat(55));

    let blast = Blast {
        point: [0.0, 0.0, 0.0],
        radius: 10.0,
        damage: [(5, 60.0), (0, 0.0), (0, 0.0)],
    };

    let targets: Vec<BlastTarget> = (0..10)
        .map(|i| BlastTarget {
            id: i,
            position: [i as f32, 0.0, 0.0],
            resistances: Resistances::default(),
            health: Health::full(TARGET_HP),
            vehicle: false,
        })
        .collect();

    let hits: Vec<BlastHit> = blast::deliver(&blast, inv, &targets);
    let mut total_bodies = 0u64;
    let mut plateau_end: Option<f32> = None;

    for hit in &hits {
        total_bodies += 1;
        println!(
            "{:>4.0} {:>8.4} {:>12} {:>12} {:>5} {:>10}",
            hit.distance,
            hit.falloff,
            hit.health_lost,
            hit.health_after.current,
            hit.died,
            hit.torn_apart
        );
        if plateau_end.is_none() && hit.falloff < 1.0 {
            plateau_end = Some(hit.distance);
        }
    }

    if let Some(d) = plateau_end {
        println!("Plateau ends at distance {d:.0} (first body with falloff < 1.0).");
    } else {
        println!("All bodies inside the plateau (falloff == 1.0).");
    }

    // Раздел 4: сводка
    println!();
    println!("== Section 4: Summary ==");
    println!("Total shots:  {total_shots}");
    println!("Total throws: {total_throws}");
    println!("Total bodies: {total_bodies}");

    if total_shots == 0 {
        println!("WARNING: no shots resolved — check weapons.txt (basic_damage > 0).");
    }
    if total_throws == 0 {
        println!("WARNING: no throws resolved — check grenades.txt or UnitInv.");
    }
    if total_bodies == 0 {
        println!("WARNING: no blast targets reached — check explosion::deliver.");
    }

    // Две вещи, которые читатель иначе неверно считает с таблиц выше. Обе — свойства собственных формул движка, а не этого стенда, и обе подтверждены чтением чисел.
    println!();
    println!("Notes:");
    println!(
        "  * At the shortest range in {DISTANCES:?} most weapons show acc% = 100. That is the \
         CONE GATE, \
         not marksmanship: the cone is the weapon's own `max_scatter` column, and where the \
         scatter radius sits below `unit_inv.accuracy_min_scatter`, `accuracy::shot_accuracy` \
         short-circuits to its maximum before evaluating the formula at all."
    );
    println!(
        "  * min_dmg == max_dmg on every row: damage has NO per-shot spread, and that is now \
         RECOVERED, not an assumption -- recon note `0x5BA9C0` shows neither PRNG is called \
         anywhere in the damage path. The randomness the original does spend on a hit goes into \
         the HIT ZONE (`sub_584AF0`, cumulative thresholds -> zone code 1..4, which then picks an \
         armour field). This port does not roll the zone yet, so armoured targets will read too \
         uniform here until it does."
    );
}

/// Считает процент точности для одной пары оружие+дистанция, точно как конвейер выстрела (нужен только для печатной колонки `acc%`, не для решения попал/промахнулся).
fn attack_accuracy_for_weapon(
    inv: &UnitInv,
    weapon: &kdgame::logic::items::WeaponInfo,
    ammo: Option<&kdgame::logic::items::AmmoInfo>,
    dist: f32,
) -> f32 {
    let inputs = ShotInputs {
        unit_accuracy: UNIT_ACCURACY,
        weapon_accuracy: weapon.basic_accuracy_percent as f32,
        falloff: attack::accuracy_falloff(ammo),
        distance: dist,
        sitting: false,
        mode: FireMode::Aimed,
    };
    accuracy::shot_accuracy(inv, inputs, attack::cone_angle_degrees(weapon)) as f32
}
