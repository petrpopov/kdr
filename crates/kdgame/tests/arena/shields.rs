//! Силовые экраны на полигоне: каждый патрон из `ammunition.txt` × расстановка щита.
//!
//! Стрелок — человек игрока со стволом того же калибра, цель — полицейский на нескольких шагах полосы. Серия выстрелов дверью ИИ (`fire_between`); ОЗ обоих возвращаются между выстрелами. Отчёт — `target/arena/shields.md`.
//!
//! Что меряется: сколько ОЗ теряют цель и стрелок без щита и под щитом. Пуля упирается в стенку цилиндра (исход `5`) и бьёт блоком радиуса `damage_radius` патрона в точке на стенке ({ДИЗ sub_5208F0, sub_40D5A0}): обычная пуля (`0.1`) защищённого не достаёт, снаряд взрывается на стенке.
//! Без окна у порта нет костей, дуло — на оси тела: строка «щит на стрелке» здесь всегда «дуло внутри».

use std::rc::Rc;

use kdgame::logic::spawn::Section;

use crate::duel::Arena;
use crate::roster::{self, TargetKind};

/// Где стоит щит в серии.
#[derive(Debug, Clone, Copy)]
enum Layout {
    None,
    /// Щит с центром на цели.
    OnTarget(f32),
    /// Щит с центром на стрелке.
    OnShooter(f32),
    /// Щит радиуса 1 за целью: ближняя к стрелку стенка идёт сквозь цель.
    WallThroughTarget,
}

impl Layout {
    const ALL: [Layout; 6] = [
        Layout::None,
        Layout::OnTarget(1.0),
        Layout::OnTarget(3.0),
        Layout::OnShooter(1.0),
        Layout::OnShooter(3.0),
        Layout::WallThroughTarget,
    ];

    fn label(self) -> String {
        match self {
            Layout::None => "без щита".to_owned(),
            Layout::OnTarget(r) => format!("щит {r} м на цели"),
            Layout::OnShooter(r) => format!("щит {r} м на стрелке"),
            Layout::WallThroughTarget => "стенка сквозь цель".to_owned(),
        }
    }
}

const SHOTS: usize = 10;
/// Шагов полосы между стрелком и целью.
const STEPS: f32 = 5.0;
const HP: i32 = 1_000_000;

#[test]
#[ignore = "полигон: cargo test -p kdgame --features arena --test arena shields -- --ignored --nocapture"]
fn shields() {
    let assets = Rc::new(kdgame::data::Assets::new(crate::common::game_dir()));
    let tables = kdgame::logic::items::ItemTables::load(&assets).expect("таблицы предметов");
    let level: String = crate::env_or("ARENA_LEVEL", crate::DEFAULT_LEVEL.to_owned());
    let filter: String = crate::env_or("ARENA_FILTER", String::new());
    let mut rows = Vec::new();
    for (ammo_name, ammo) in &tables.ammunition {
        if !filter.is_empty() && !ammo_name.contains(&filter) {
            continue;
        }
        let Some((weapon_name, _)) = tables
            .weapons
            .iter()
            .find(|(_, weapon)| (weapon.caliber - ammo.caliber).abs() < 1e-3)
        else {
            continue;
        };
        let mut arena = Arena::new(&assets, &level, crate::SEED);
        arena.make_police_hostile();
        let mut cells = Vec::new();
        for layout in Layout::ALL {
            cells.push(series(&mut arena, weapon_name, ammo_name, layout));
        }
        eprintln!(
            "arena: shields {ammo_name} ({weapon_name}, r {}) -> {}",
            ammo.damage_radius,
            cells
                .iter()
                .zip(Layout::ALL)
                .map(|(cell, layout)| format!("{}: {cell}", layout.label()))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        rows.push((
            ammo_name.clone(),
            weapon_name.clone(),
            ammo.damage_radius,
            cells,
        ));
    }
    let mut md = String::from("# Силовые экраны: урон за серию\n\n");
    md += &format!(
        "Уровень `{level}`, {SHOTS} выстрелов, цель в {STEPS} шагах полосы. Ячейка: ОЗ, потерянные целью / стрелком.\n\n"
    );
    md += "| патрон | ствол | радиус |";
    for layout in Layout::ALL {
        md += &format!(" {} |", layout.label());
    }
    md += "\n|---|---|---|";
    for _ in Layout::ALL {
        md += "---|";
    }
    md += "\n";
    for (ammo, weapon, radius, cells) in &rows {
        md += &format!("| {ammo} | {weapon} | {radius} |");
        for cell in cells {
            md += &format!(" {cell} |");
        }
        md += "\n";
    }
    let dir = crate::out_dir();
    std::fs::create_dir_all(&dir).expect("каталог отчёта");
    std::fs::write(dir.join("shields.md"), md).expect("отчёт");
    eprintln!(
        "arena: shields: {} патронов, отчёт {}",
        rows.len(),
        dir.join("shields.md").display()
    );
    assert!(
        !rows.is_empty(),
        "ни одного патрона под фильтром {filter:?}"
    );
}

/// Одна серия: свежие стрелок и цель, щит по расстановке, `SHOTS` выстрелов. Ответ — «цель/стрелок» или причина, почему серии нет.
fn series(arena: &mut Arena, weapon: &str, ammo: &str, layout: Layout) -> String {
    arena.scene.debug_clear_shields();
    let Some(shooter) = arena.spawn(
        roster::row(Section::People, "player", "player", 0),
        arena.lane.hexes[1],
    ) else {
        return "стрелок не посажен".to_owned();
    };
    let Some((target, _)) = arena.place_target(TargetKind::Bare, "player", STEPS * arena.lane.step)
    else {
        arena.remove(shooter);
        return "цель не посажена".to_owned();
    };
    arena.scene.body_mut(shooter).accuracy_bonus = 10_000;
    let (a, b) = (
        arena.scene.body(shooter).position,
        arena.scene.body(target).position,
    );
    let shield = match layout {
        Layout::None => None,
        Layout::OnTarget(radius) => Some((b, radius)),
        Layout::OnShooter(radius) => Some((a, radius)),
        Layout::WallThroughTarget => {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = (dx * dx + dy * dy).sqrt();
            Some(([b[0] + dx / length, b[1] + dy / length, b[2]], 1.0))
        }
    };
    if let Some((at, radius)) = shield {
        arena.scene.debug_place_shield(at, 3, radius, "spc_shield");
    }
    let (mut target_lost, mut shooter_lost, mut refused) = (0, 0, 0);
    for _ in 0..SHOTS {
        for body in [shooter, target] {
            arena.scene.body_mut(body).health = Some(kdgame::logic::health::Health::full(HP));
        }
        arena.scene.debug_arm_weapon(shooter, weapon, ammo);
        let positions = (a, b);
        if !arena.scene.debug_fire_between(shooter, target) {
            refused += 1;
            continue;
        }
        arena.scene.debug_finish_shot();
        for (body, lost) in [(target, &mut target_lost), (shooter, &mut shooter_lost)] {
            *lost += arena
                .scene
                .try_body(body)
                .and_then(|placement| placement.health)
                .map_or(HP, |health| HP - health.current);
        }
        arena.scene.body_mut(shooter).position = positions.0;
        arena.scene.body_mut(target).position = positions.1;
    }
    arena.remove(target);
    arena.remove(shooter);
    let mut cell = format!("{target_lost}/{shooter_lost}");
    if refused > 0 {
        cell += &format!(" (отказов {refused})");
    }
    cell
}
