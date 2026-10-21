//! Очередь `storm_tank` по `battlemaster` на `c_road44` («Власть Закона»): искры трассера и урон снаряда по крупному корпусу.

use crate::common::gpu::test_device;
use kdgame::testkit::gpu::{self, Target};
use std::rc::Rc;
use std::time::Duration;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::spawn::{ItemCell, Section, SpawnEntry};
use skin_ui::scene::GpuScene;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const W: u32 = 800;
const H: u32 = 600;

fn row(section: Section, people: &str, team: &str, record: usize) -> SpawnEntry {
    SpawnEntry {
        section,
        people: people.to_owned(),
        phase: Vec::new(),
        zone: String::new(),
        quantity: 1,
        label: String::new(),
        direction: "3".to_owned(),
        team: team.to_owned(),
        hands: ItemCell::Empty,
        implants: ItemCell::Empty,
        backpack: ItemCell::Empty,
        body: ItemCell::Empty,
        head: ItemCell::Empty,
        knee_left: ItemCell::Empty,
        knee_right: ItemCell::Empty,
        dont_spawn_if_no_space: false,
        record,
    }
}

fn save(name: &str, pixels: &[u8]) {
    let Some(dir) = std::env::var_os("KDR_CAPTURE_DIR") else {
        return;
    };
    let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
    let mut encoder = png::Encoder::new(file, W, H);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("header")
        .write_image_data(pixels)
        .expect("data");
}

fn nearest_hex(scene: &GameScene, point: [f32; 2]) -> usize {
    let grid = scene.debug_grid().expect("grid");
    grid.hexes
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a.center[0] - point[0]).powi(2) + (a.center[1] - point[1]).powi(2);
            let db = (b.center[0] - point[0]).powi(2) + (b.center[1] - point[1]).powi(2);
            da.total_cmp(&db)
        })
        .map(|(i, _)| i)
        .expect("hexes")
}

/// **Очередь `storm_tank` по `battlemaster`** на `c_road44` «Власти Закона» — жалоба владельца 2026-10-21: «одна очередь идёт в цель, ещё две-три под 90° и больше», и робот не получал урона.
/// 1. Искры `SpangleEffect` трассера `trace_fat_explosive` держатся у линии очереди: поперечный разброс — от ЕДИНИЧНОГО направления ({ДИЗ sub_4E33D0} `+120..+128`), не от мировых координат цели.
/// 2. Снаряд (радиус 2), разорвавшийся на корпусе робота, ловит робота: дальность — до ящика позы ({ДИЗ sub_401760}, `entity+0x214`), а не до цилиндра человека у ног.
///
/// Кадры пишутся в PNG, если задан `KDR_CAPTURE_DIR`.
#[test]
fn a_storm_tank_burst_stays_on_its_line_and_hurts_the_battlemaster() {
    let Some(base) = kdgame::testkit::paths::stock_dir() else {
        kdgame::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "c_road44") else {
        kdgame::testkit::skip::no_case("c_road44 не загрузился");
        return;
    };
    gpu::render_pixels(&mut scene, &device, &queue, Target::new(W, H, FORMAT));
    let Some(bm) = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "battlemaster" && p.health.is_some())
        .map(|(i, _)| i)
    else {
        kdgame::testkit::skip::no_case("на c_road44 нет battlemaster");
        return;
    };
    // Танк — где его держал владелец (лог 14-04-50: гекс 5570, (41.25, 29.9)).
    let tank_hex = nearest_hex(&scene, [41.25, 29.9]);
    let tank = scene.debug_spawn_row(row(Section::Vehicles, "storm_tank", "none", 9001), tank_hex);
    assert!(tank != 0, "storm_tank не посажен");
    scene.debug_mark_ever_seen(tank);
    scene.debug_mark_ever_seen(bm);
    let mut ctx = kdgame::testkit::ctx();
    for _ in 0..3 {
        scene.tick(Duration::from_secs_f32(1.0 / 30.0), &mut ctx);
        gpu::render_pixels(&mut scene, &device, &queue, Target::new(W, H, FORMAT));
    }
    let muzzle = glam::Vec3::from(scene.debug_bullet_muzzle(tank).expect("дуло танка"));
    let aim = glam::Vec3::from(scene.debug_aim_candidates(bm)[0]);
    let dir = (aim - muzzle).normalize();
    let hp_before = scene.body(bm).health.map_or(0, |h| h.current);
    let middle = (glam::Vec3::from(scene.body(tank).position)
        + glam::Vec3::from(scene.body(bm).position))
        * 0.5;
    let camera_hex = nearest_hex(&scene, [middle.x, middle.y]);
    scene.body_mut(tank).current_mp = Some(500);
    assert!(scene.debug_fire_between(tank, bm), "танк не выстрелил");
    let mut sparks = 0;
    let mut worst: f32 = 0.0;
    for frame in 0..60 {
        scene.debug_camera_to(camera_hex);
        scene.tick(Duration::from_secs_f32(1.0 / 30.0), &mut ctx);
        let now = scene.clock_seconds();
        for (system, sprites) in scene.debug_effect_sprites(now) {
            if system != "tracer_explosive_spangle" {
                continue;
            }
            for sprite in sprites {
                let offset = glam::Vec3::from(sprite.position) - muzzle;
                let across = (offset - dir * offset.dot(dir)).length();
                worst = worst.max(across);
                sparks += 1;
            }
        }
        let pixels = gpu::render_pixels(&mut scene, &device, &queue, Target::new(W, H, FORMAT));
        if frame % 4 == 0 {
            save(&format!("tank_burst_{frame:02}.png"), &pixels);
        }
    }
    let hp_after = scene.body(bm).health.map_or(0, |h| h.current);
    eprintln!("искр {sparks}, дальше всех от линии {worst:.2} м; ОЗ battlemaster {hp_before} -> {hp_after}");
    assert!(sparks > 0, "искры трассера не рисовались");
    // Меряется от линии ПРИЦЕЛА, а пуля уходит от неё до конуса 10° (≈2.8 м на 16 м), плюс разлёт искры за жизнь ≤ 0.3 с со скоростью ≤ 2√3 (≈1 м). Старая формула (мировые координаты цели) давала 34 м.
    assert!(worst < 4.0, "искры ушли поперёк очереди на {worst:.2} м");
    assert!(
        hp_after < hp_before,
        "снаряды на корпусе не задели battlemaster: ОЗ {hp_before} -> {hp_after}"
    );
}
