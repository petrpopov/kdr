//! **Залп ракетного танка мимо разбитого блока** — на настоящей позе, из обеих труб.
//!
//! ⛔ Причина: владелец (2026-10-16, лог 16-47-32, cityhall фаза 3) видел, как танк четыре хода подряд бьёт куда-то в сторону и сдаёт ход. Цель — страж `trade_coalition` за остановкой, на линии стоял `big_block_12`, разбитый пулей задолго до того. Линия огня блока уже не видела, а трасса ракеты шла по слепку загрузки: ракеты рвались о пустое место.
//! Из «скрытого» залпа ракеты долетали, из видимого — нет: дело не в камере, а в трубе. Флаг двух костей дула (`Vehicle+0x3E0`) копится всей историей вызовов: скрытый залп зовёт слот 5 трижды, и после него ракеты летят из `RTank_gun03`, чья линия и цепляла место блока.

use crate::common::game_dir;
use crate::common::gpu::test_device;
use std::rc::Rc;
use std::time::Duration;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuFrame, GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const W: u32 = 320;
const H: u32 = 240;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

/// Кадр нужен ради позы: кости труб берутся из нарисованной модели.
fn render(scene: &mut GameScene, device: &wgpu::Device, queue: &wgpu::Queue) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tank-rocket-color"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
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
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width: W,
            height: H,
            scale_factor: 1.0,
        };
        scene.render(&mut ctx, &mut frame);
    }
    queue.submit([encoder.finish()]);
}

fn tick(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_secs_f32(1.0 / 30.0), &mut ctx);
}

/// Залп танка с расстановки из лога; `second_barrel` — флаг дула на `Bone two` (`RTank_gun03`). Ответ — точка последнего взрыва и где стоит страж.
fn salvo(second_barrel: bool) -> ([f32; 3], [f32; 3]) {
    let (device, queue) = test_device();
    let assets = Rc::new(Assets::new(game_dir()));
    kdgame::logic::campaign::with(|campaign| campaign.set_phase(3));
    let mut scene = GameScene::load(assets, "cityhall").expect("cityhall грузится");
    render(&mut scene, &device, &queue);
    let tank = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "rocket_tank_police")
        .map(|(number, _)| number)
        .expect("на cityhall фазы 3 стоит ракетный танк");
    // Страж `trade_coalition` из скрипта (`spawnz(guard)`), на его клетке из лога.
    let guard = scene.debug_spawn_at("guard", 3811);
    assert_ne!(guard, 0, "spawnz(guard) сажает стража");
    assert!(scene.debug_teleport_body(tank, 3386));
    let at = scene.body(tank).position;
    scene.debug_place_body(tank, at);
    assert!(scene.debug_face_toward(tank, guard));
    scene.debug_mark_ever_seen(tank);
    scene.body_mut(tank).current_mp = Some(500);
    assert!(
        scene.debug_destroy_object("big_block_12"),
        "big_block_12 разрушаем"
    );
    // Камера на танке: поза модели обновляется, кости труб есть.
    for _ in 0..5 {
        assert!(scene.debug_camera_to(3386));
        tick(&mut scene);
        render(&mut scene, &device, &queue);
    }
    scene.debug_set_muzzle_flag(tank, second_barrel);
    assert!(
        scene.debug_fire_between(tank, guard),
        "танк стреляет по стражу"
    );
    for _ in 0..300 {
        assert!(scene.debug_camera_to(3386));
        tick(&mut scene);
        render(&mut scene, &device, &queue);
        if !scene.debug_shot_playing() {
            break;
        }
    }
    let blast = scene
        .debug_last_blast_point()
        .expect("залп долетел и взорвался");
    (blast, scene.body(guard).position)
}

/// Из какой трубы ни летит ракета, место разбитого блока её не останавливает: взрыв у стража, а не у остановки.
#[test]
fn a_rocket_from_either_barrel_flies_past_the_broken_block_to_the_guard() {
    for second_barrel in [false, true] {
        let (blast, guard) = salvo(second_barrel);
        let off = ((blast[0] - guard[0]).powi(2) + (blast[1] - guard[1]).powi(2)).sqrt();
        eprintln!(
            "труба {second_barrel}: взрыв {blast:?}, страж {guard:?}, {off:.2} по горизонтали"
        );
        assert!(
            off < 3.0,
            "труба {}: ракета взорвалась в {blast:?}, в {off:.2} от стража {guard:?} — её остановило что-то по пути",
            if second_barrel { "RTank_gun03" } else { "RTank_gun02" }
        );
    }
}
