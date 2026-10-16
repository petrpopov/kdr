//! **Машина ловит пулю своим корпусом, а не цилиндром человека.** Жалоба владельца 2026-10-16 (лог 2026-10-15 23-55-22, cityhall): Джоб в 3.7 единицах от танка `rocket_tank_police` попадал очередями ~28% пуль, хотя трассеры летели в танк.
//! Оригинал решает исход трассой отклонённого луча по МЕШУ сущности ({ДИЗ 0x5BDF90}/{ДИЗ 0x5BDCA0} → `sub_5BDE90`; {ДИЗ 0x51FFD0} → `sub_547DA0` → `RealEntity::trace` {ДИЗ 0x44A9C0}); порт трассирует треугольники нарисованной позы. Бросок нулевой точности промахивается всегда, поэтому каждая долетевшая до корпуса пуля — заслуга трассы; сквозь просветы между лапами паука отклонённая пуля проходит, как у оригинала.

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

/// Нижний и верхний углы ящика позы.
type PosedBox = ([f32; 3], [f32; 3]);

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

/// Машины cityhall: после кадра у каждой есть поза шире человека, и стрелок с нулевой точностью из 3.5 единиц ранит машину пулями, которые бросок «промахнул» (исход решила трасса по корпусу). Машины перебираются от широкой к узкой: берётся первая, по которой нашлась чистая линия (часть стоит в геометрии уровня).
#[test]
fn a_zero_accuracy_burst_from_close_range_still_lands_on_a_machine() {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    let tables = ItemTables::load(&assets).expect("таблицы предметов");
    let mut scene = GameScene::load(assets, "cityhall").expect("cityhall must load");
    render_frame(&mut scene, &device, &queue);

    let width = |b: PosedBox| (b.1[0] - b.0[0]).max(b.1[1] - b.0[1]);
    let mut machines: Vec<(usize, PosedBox)> = scene
        .bodies()
        .filter(|(_, p)| p.is_vehicle && p.health.is_some())
        .map(|(i, _)| i)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|m| scene.debug_bullet_posed_box(m).map(|b| (m, b)))
        .collect();
    assert!(
        !machines.is_empty(),
        "после кадра у машин cityhall есть ящики позы"
    );
    machines.sort_by(|a, b| width(b.1).total_cmp(&width(a.1)));
    let shooter = scene
        .bodies()
        .find(|(_, p)| {
            !p.is_vehicle
                && p.health.is_some()
                && kdgame::logic::carried::armed_slot(&p.inventory, &tables).is_some()
        })
        .map(|(i, _)| i)
        .expect("на cityhall есть вооружённый человек");

    let (mut arrived, mut landed) = (0, 0);
    let mut machine = machines[0].0;
    'machines: for &(candidate, posed) in &machines {
        machine = candidate;
        eprintln!(
            "machine #{machine} {}: posed box {posed:?}",
            scene.body(machine).sys_name
        );
        assert!(
            width(posed) > 1.0,
            "машина шире цилиндра человека (диаметр 1.0): {posed:?}"
        );
        let ground = scene.body(machine).position[2];
        let centre = [
            (posed.0[0] + posed.1[0]) * 0.5,
            (posed.0[1] + posed.1[1]) * 0.5,
        ];
        let reach = 3.5 + width(posed) * 0.5;
        for step in 0..16 {
            let angle = step as f32 * std::f32::consts::TAU / 16.0;
            assert!(scene.debug_place_body(
                shooter,
                [
                    centre[0] + reach * angle.cos(),
                    centre[1] + reach * angle.sin(),
                    ground,
                ],
            ));
            {
                let body = scene.body_mut(shooter);
                body.accuracy_bonus = -10_000;
                body.current_mp = Some(5000);
                if let Some((slot, _)) =
                    kdgame::logic::carried::armed_slot(&body.inventory, &tables)
                {
                    assert!(kdgame::logic::carried::set_rounds(
                        &mut body.inventory,
                        slot,
                        100
                    ));
                }
            }
            // Дуло — кость НАРИСОВАННОЙ фигуры: кадр применяет пуш трансформа.
            render_frame(&mut scene, &device, &queue);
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
                break 'machines;
            }
        }
        if arrived > 0 {
            break;
        }
    }
    eprintln!("machine #{machine}: landed {landed} of {arrived}");
    assert!(arrived > 0, "ни одна пуля не долетела ни до одной машины");
    assert!(
        landed > 0,
        "вплотную к машине исход решает трасса по её корпусу, а не бросок: попало {landed} из {arrived}"
    );
}
