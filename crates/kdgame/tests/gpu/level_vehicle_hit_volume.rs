//! **Машина ловит пулю своим корпусом, а не цилиндром человека.** Жалоба владельца 2026-10-16 (лог 2026-10-15 23-55-22, cityhall): Джоб в 3.7 единицах от танка `rocket_tank_police` попадал очередями ~28% пуль, хотя трассеры летели в танк.
//! Оригинал решает исход трассой отклонённого луча по МЕШУ сущности ({ДИЗ 0x5BDF90}/{ДИЗ 0x5BDCA0} → `sub_5BDE90`; {ДИЗ 0x51FFD0} → `sub_547DA0`); порт берёт ящик нарисованной позы машины. Вплотную к большой машине промахов не бывает.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::items::ItemTables;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn render_frame(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hit-volume-color"),
        size: wgpu::Extent3d {
            width: 320,
            height: 240,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width: 320,
        height: 240,
        scale_factor: 1.0,
    };
    scene.render(&mut ctx, &mut frame);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::Maintain::Wait);
}

/// Самая большая машина cityhall (танк, если он заселён, иначе паук): после кадра у неё есть ящик позы шире человека, и стрелок с нулевой точностью из 3.5 единиц ранит её КАЖДОЙ долетевшей пулей.
#[test]
fn a_zero_accuracy_burst_from_close_range_lands_every_bullet_on_a_machine() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let mut scene = GameScene::load(assets, "cityhall").expect("cityhall must load");
    render_frame(&mut scene, &device, &queue);

    let machines: Vec<usize> = scene
        .bodies()
        .filter(|(_, p)| p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect();
    assert!(!machines.is_empty(), "на cityhall есть машины");
    let width = |b: ([f32; 3], [f32; 3])| (b.1[0] - b.0[0]).max(b.1[1] - b.0[1]);
    let machine = machines
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let wa = scene.debug_bullet_posed_box(a).map_or(0.0, width);
            let wb = scene.debug_bullet_posed_box(b).map_or(0.0, width);
            wa.total_cmp(&wb)
        })
        .expect("машина");
    let posed = scene
        .debug_bullet_posed_box(machine)
        .expect("после кадра у машины есть ящик позы");
    eprintln!(
        "machine #{machine} {}: posed box {posed:?}",
        scene.body(machine).sys_name
    );
    assert!(
        width(posed) > 1.0,
        "машина шире цилиндра человека (диаметр 1.0): {posed:?}"
    );

    // Стрелок — любой вооружённый человек; ставится в 3.5 единицах от машины, перебором направлений до первого спуска с чистой линией.
    let shooter = scene
        .bodies()
        .find(|(_, p)| {
            !p.is_vehicle
                && p.health.is_some()
                && kdgame::logic::carried::armed_slot(&p.inventory, &tables).is_some()
        })
        .map(|(i, _)| i)
        .expect("на cityhall есть вооружённый человек");
    let at = scene.body(machine).position;
    let centre = [
        (posed.0[0] + posed.1[0]) * 0.5,
        (posed.0[1] + posed.1[1]) * 0.5,
    ];
    let reach = 3.5 + width(posed) * 0.5;
    let (mut arrived, mut landed) = (0, 0);
    for step in 0..16 {
        let angle = step as f32 * std::f32::consts::TAU / 16.0;
        {
            let body = scene.body_mut(shooter);
            body.position = [
                centre[0] + reach * angle.cos(),
                centre[1] + reach * angle.sin(),
                at[2],
            ];
            body.accuracy_bonus = -10_000;
            body.current_mp = Some(5000);
            if let Some((slot, _)) = kdgame::logic::carried::armed_slot(&body.inventory, &tables) {
                assert!(kdgame::logic::carried::set_rounds(
                    &mut body.inventory,
                    slot,
                    100
                ));
            }
        }
        if let Some(health) = scene.body(machine).health {
            scene.body_mut(machine).health = Some(kdgame::logic::health::Health {
                current: health.max,
                max: health.max,
            });
        }
        scene.debug_drain_trace();
        if !scene.debug_fire_between(shooter, machine) {
            continue;
        }
        scene.debug_finish_shot();
        for event in scene.debug_drain_trace() {
            if event.kind == "shot_hit" && event.target == Some(machine) {
                arrived += 1;
                landed += usize::from(event.data.contains("landed=true"));
            }
        }
        if arrived >= 8 {
            break;
        }
    }
    eprintln!("machine #{machine}: landed {landed} of {arrived}");
    assert!(arrived > 0, "ни одна пуля не долетела до машины");
    assert_eq!(
        landed, arrived,
        "вплотную к машине исход решает трасса по её корпусу: попало {landed} из {arrived}"
    );
}
